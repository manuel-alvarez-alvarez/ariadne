use std::collections::{BTreeMap, BTreeSet, HashSet};

use ariadne_api::models::ModelDto;
use ariadne_core::models::{ModelRank, agent_of};
use ariadne_core::{AttentionReason, Seat, SessionStatus};
use ariadne_store::{AgentSession, NewAgentEvent, Result, SessionFilter, Store};
use tracing::{info, warn};

use crate::attention;
use crate::launcher::Launcher;

use super::SPAWN_RETRY_BUDGET;
use super::starts::{Item, Rank, Start, is_paced};

/// Why an exhausted session has no automatic recovery left to try, and how
/// many switches it already spent getting there — the detail the "Needs
/// attention" recovery producer's `quota` item summary names, read as a
/// standing fact rather than acted on. `None` where a session already
/// switched, or one still mid-switch, is not this producer's business:
/// only one automatic recovery has spent its whole budget on reaches here,
/// the same conditions [`Scheduler::auto_switch_exhausted`] gives up on.
///
/// Unlike the sweep, this propagates a store error rather than quietly
/// skipping: a producer that cannot tell a genuine exhaustion from a store
/// that would not answer must say so, not guess "no recovery left" from a
/// read that simply failed.
pub(crate) async fn recovery_block(
    store: &Store,
    launcher: &Launcher,
    session: &AgentSession,
) -> Result<Option<QuotaBlock>> {
    if store.switched_successor(&session.id).await?.is_some() {
        // A successor is already running this session's work: recovery
        // already acted, and the old row is not the one left to answer.
        return Ok(None);
    }
    if !launcher.cfg.live_settings().auto_switch {
        return Ok(Some(QuotaBlock {
            switches: 0,
            reason: "automatic model switching is disabled",
        }));
    }
    let (used, switches) = switch_chain(store, session).await?;
    if switches >= SPAWN_RETRY_BUDGET {
        return Ok(Some(QuotaBlock {
            switches,
            reason: "spent its automatic switch budget",
        }));
    }
    Ok(
        match switch_target(store, launcher, session, &used).await? {
            Some(_) => None,
            None => Some(QuotaBlock {
                switches,
                reason: "no other model is available to switch to",
            }),
        },
    )
}

/// Why a session's model is still exhausted, and how many automatic
/// switches it already spent: [`recovery_block`]'s answer, not acted on.
pub(crate) struct QuotaBlock {
    pub switches: u32,
    pub reason: &'static str,
}

#[derive(Clone)]
pub(super) struct ExhaustedNotice {
    goal_id: String,
    /// The column of the agent that moved, and the title of its task.
    column: String,
    task_title: String,
    old_model: String,
    new_model: String,
}

impl super::Scheduler {
    pub(super) async fn exhausted_sweep(&mut self) {
        let Ok(sessions) = self
            .store
            .list_sessions(SessionFilter {
                attention_only: true,
                ..Default::default()
            })
            .await
        else {
            return;
        };
        for session in sessions
            .into_iter()
            .filter(|session| session.attention_reason() == Some(AttentionReason::Exhausted))
        {
            // The switch of a task's or a request's session starts an agent,
            // so it takes its turn in the full pass.
            match session
                .task_id
                .as_ref()
                .or(session.pull_request_id.as_ref())
            {
                Some(id) if is_paced(&session) => self
                    .starts
                    .queue(Rank::under_way(id), Item::Switch(session.id)),
                _ => self.auto_switch_exhausted(&session).await,
            }
        }
    }

    pub(super) async fn auto_switch_exhausted(&mut self, session: &AgentSession) {
        // An explainer never moves to another model: it fails (explanations).
        if session.status() != SessionStatus::Exited || session.seat() == Some(Seat::Explainer) {
            return;
        }
        if session.attention_reason() != Some(AttentionReason::Exhausted)
            || !attention::work_is_active(&self.store, session).await
        {
            return;
        }
        if self
            .store
            .switched_successor(&session.id)
            .await
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        if !self.launcher.cfg.live_settings().auto_switch {
            return;
        }
        // A store that would not answer is waited out for the next sweep
        // (scheduler-attention-and-watchdogs, "Budget for the agent"): neither
        // call spends a switch attempt on it.
        let Ok((used, switches)) = switch_chain(&self.store, session).await else {
            return;
        };
        if switches >= SPAWN_RETRY_BUDGET {
            self.fail_exhausted_task(session).await;
            return;
        }
        let model = match switch_target(&self.store, &self.launcher, session, &used).await {
            Ok(Some(model)) => model,
            Ok(None) => {
                self.fail_exhausted_task(session).await;
                return;
            }
            Err(_) => return,
        };
        // A new agent starts: it waits as any other start does. The pass of
        // its task or request says why.
        if let Some(id) = session
            .task_id
            .as_ref()
            .or(session.pull_request_id.as_ref())
            && is_paced(session)
            && !matches!(
                self.blocked(
                    Rank::under_way(id),
                    Item::Switch(session.id.clone()),
                    Start::Work,
                    Some(&session.id),
                )
                .await,
                Ok(None)
            )
        {
            return;
        }
        match self
            .launcher
            .switch_session(&session.id, &model, None, "exhausted")
            .await
        {
            Ok(next) => {
                if next.id == session.id {
                    let _ = self
                        .store
                        .create_event(NewAgentEvent {
                            session_id: Some(session.id.clone()),
                            task_id: session.task_id.clone(),
                            kind: "session.auto_switch".into(),
                            payload: serde_json::json!({"model": session.model}),
                        })
                        .await;
                    let _ = self.store.clear_session_attention(&session.id).await;
                }
                info!(session = %session.id, to = %next.id, model, "switched an exhausted session");
                if let (Some(goal_id), Some(task_id), Some(Seat::Agent)) =
                    (&session.goal_id, &session.task_id, session.seat())
                {
                    let task = self.store.get_task(task_id).await.ok();
                    let column = match &session.task_agent_id {
                        Some(id) => self.store.get_task_agent(id).await.ok().map(|a| a.step),
                        None => None,
                    }
                    .or_else(|| task.as_ref().and_then(|task| task.step.clone()))
                    .unwrap_or_default();
                    self.exhausted_notices.insert(
                        format!("{}:{switches}", session.id),
                        ExhaustedNotice {
                            goal_id: goal_id.clone(),
                            column,
                            task_title: task.as_ref().map_or_else(
                                || task_id.clone(),
                                crate::agents::prompts::task_title,
                            ),
                            old_model: session.model.clone(),
                            new_model: model,
                        },
                    );
                    self.tell_exhausted_notices().await;
                }
            }
            Err(error) => {
                warn!(session = %session.id, error = %format!("{error:#}"), "switching an exhausted session failed");
            }
        }
    }

    /// No switch is left for an exhausted column agent: its task fails, and
    /// an automatic retry is scheduled (scheduler-attention-and-watchdogs,
    /// "Automatic retry"). The task of a passed fan-out step does not
    /// fail.
    async fn fail_exhausted_task(&mut self, session: &AgentSession) {
        let (Some(task_id), true, None) = (
            &session.task_id,
            session.is_step_agent(),
            &session.pull_request_id,
        ) else {
            return;
        };
        // A task that waits for its subtasks keeps its wait: the subtasks
        // have the work, and the flag of the session tells the user
        // (scheduler-attention-and-watchdogs, "Given-up orchestrator of a
        // waiting task").
        if self
            .store
            .get_task(task_id)
            .await
            .is_ok_and(|task| task.waits_for_subtasks())
        {
            return;
        }
        self.fail_for_retry(
            task_id,
            "its session ran out of its model limit and no model is left to switch to",
        )
        .await;
        // The failed task must not carry the flag into a manual retry.
        if let Err(error) = self.store.clear_session_attention(&session.id).await {
            warn!(session = %session.id, %error, "clearing the exhausted flag failed");
        }
    }

    pub(super) async fn tell_exhausted_notices(&mut self) {
        for (old_session, notice) in self.exhausted_notices.clone() {
            let Ok(orchestrators) = self
                .live_sessions(&notice.goal_id, None, Seat::Orchestrator)
                .await
            else {
                continue;
            };
            let Some(orchestrator) = orchestrators.first() else {
                continue;
            };
            let text = crate::agents::prompts::exhausted_switch_notice(
                ariadne_store::defaults::exhausted_switch_notice(),
                &notice.column,
                &notice.task_title,
                &notice.old_model,
                &notice.new_model,
            );
            if self.hand_prompt(orchestrator, text) {
                self.exhausted_notices.remove(&old_session);
            }
        }
    }
}

/// Every model this session's switch chain has already stood on, and how
/// many of its links were spent on an exhaustion — read from the chain's own
/// `session.switched`/`session.auto_switch` events rather than kept apart,
/// so nothing here can drift from what a switch actually recorded.
///
/// A store error anywhere on the walk — the chain's own events, or a
/// predecessor `switched_from` names — propagates rather than reading as
/// the chain simply having ended: a link this function could not read is
/// not a link it can say was never there.
async fn switch_chain(store: &Store, session: &AgentSession) -> Result<(HashSet<String>, u32)> {
    let mut used = HashSet::new();
    let mut switches = 0;
    let mut current = Some(session.clone());
    while let Some(row) = current {
        used.insert(row.model.clone());
        let events = store.list_session_events(&row.id).await?;
        for model in events.iter().filter_map(|event| {
            (event.kind == "session.auto_switch")
                .then(|| serde_json::from_str::<serde_json::Value>(&event.payload).ok())
                .flatten()
                .and_then(|payload| {
                    payload
                        .get("model")
                        .and_then(|model| model.as_str())
                        .map(str::to_string)
                })
        }) {
            used.insert(model);
        }
        switches += events
            .iter()
            .filter(|event| {
                event.kind == "session.switched"
                    && serde_json::from_str::<serde_json::Value>(&event.payload)
                        .ok()
                        .and_then(|payload| payload.get("reason").cloned())
                        .and_then(|reason| reason.as_str().map(str::to_string))
                        .as_deref()
                        == Some("exhausted")
            })
            .count() as u32;
        current = match row.switched_from.as_deref() {
            Some(id) => Some(store.get_session(id).await?),
            None => None,
        };
    }
    Ok((used, switches))
}

/// A store error on the catalog's own ranks or disabled list propagates; an
/// unranked model, or one ranked `local`, legitimately has no target and
/// answers `Ok(None)` rather than an error — the ranks read worked, the
/// model simply is not in it.
async fn switch_target(
    store: &Store,
    launcher: &Launcher,
    session: &AgentSession,
    used: &HashSet<String>,
) -> Result<Option<String>> {
    // A model of an AI gateway has the rank `local`, whatever is stored.
    if launcher
        .registry
        .gateway_of(&session.model)
        .await?
        .is_some()
    {
        return Ok(None);
    }
    let ranks = store.model_ranks().await?;
    let disabled = store.disabled_models().await?;
    let mut models = launcher.registry.models().await;
    models.retain(|model| model.gateway.is_none());
    Ok(ranked_target(
        &session.model,
        &ranks,
        models,
        &disabled,
        used,
    ))
}

/// Pick the next model from the live catalog after the store supplied the
/// user's ranks and disabled rows. Kept separate from the I/O above because
/// rank order is a small, exhaustive decision table in its own right.
fn ranked_target(
    current: &str,
    ranks: &BTreeMap<String, ModelRank>,
    models: Vec<ModelDto>,
    disabled: &BTreeSet<String>,
    used: &HashSet<String>,
) -> Option<String> {
    let &rank = ranks.get(current)?;
    if rank == ModelRank::Local {
        return None;
    }
    let own_agent = agent_of(current);
    let mut rank_order = vec![rank];
    match rank {
        ModelRank::Fast => rank_order.push(ModelRank::Balanced),
        ModelRank::Balanced => {
            rank_order.push(ModelRank::Frontier);
            rank_order.push(ModelRank::Fast);
        }
        // Never up into `flagship`: its cost is the user's to choose.
        ModelRank::Frontier => rank_order.push(ModelRank::Balanced),
        ModelRank::Flagship => rank_order.push(ModelRank::Frontier),
        ModelRank::Local => return None,
    }
    for wanted_rank in rank_order {
        for same_agent in [false, true] {
            if let Some(model) = models.iter().find(|model| {
                !disabled.contains(&model.id)
                    && !used.contains(&model.id)
                    && ranks.get(&model.id) == Some(&wanted_rank)
                    && (model.agent_id == own_agent) == same_agent
            }) {
                return Some(model.id.clone());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet, HashSet};

    use ariadne_api::models::ModelDto;
    use ariadne_core::models::ModelRank;

    use super::ranked_target;

    fn model(id: &str) -> ModelDto {
        let (agent_id, _) = id.split_once(':').unwrap();
        ModelDto {
            id: id.to_string(),
            agent_id: agent_id.to_string(),
            description: None,
            efforts: Vec::new(),
            enabled: true,
            rank: None,
            gateway: None,
        }
    }

    #[test]
    fn rank_ladder_prefers_another_agent_then_the_rank_above_then_below() {
        for (ranks, expected) in [
            (
                vec![
                    ("codex:old", ModelRank::Balanced),
                    ("codex:same", ModelRank::Balanced),
                    ("other:old-model", ModelRank::Balanced),
                ],
                Some("other:old-model"),
            ),
            (
                vec![
                    ("codex:old", ModelRank::Balanced),
                    ("codex:same", ModelRank::Balanced),
                    ("other:frontier", ModelRank::Frontier),
                ],
                Some("codex:same"),
            ),
            (
                vec![
                    ("codex:old", ModelRank::Balanced),
                    ("codex:same", ModelRank::Balanced),
                ],
                Some("codex:same"),
            ),
            (
                vec![
                    ("codex:old", ModelRank::Balanced),
                    ("other:frontier", ModelRank::Frontier),
                    ("other:fast", ModelRank::Fast),
                ],
                Some("other:frontier"),
            ),
            (
                vec![
                    ("codex:old", ModelRank::Balanced),
                    ("other:fast", ModelRank::Fast),
                ],
                Some("other:fast"),
            ),
            // A flagship model steps down to frontier.
            (
                vec![
                    ("codex:old", ModelRank::Flagship),
                    ("other:frontier", ModelRank::Frontier),
                    ("other:balanced", ModelRank::Balanced),
                ],
                Some("other:frontier"),
            ),
            // Nothing steps up into flagship: frontier goes down instead.
            (
                vec![
                    ("codex:old", ModelRank::Frontier),
                    ("other:flagship", ModelRank::Flagship),
                    ("other:balanced", ModelRank::Balanced),
                ],
                Some("other:balanced"),
            ),
            (
                vec![
                    ("codex:old", ModelRank::Frontier),
                    ("other:flagship", ModelRank::Flagship),
                ],
                None,
            ),
        ] {
            let ranks: BTreeMap<_, _> = ranks
                .iter()
                .map(|(id, rank)| ((*id).to_string(), *rank))
                .collect();
            let models = ranks.keys().map(|id| model(id)).collect();
            let used = HashSet::from(["codex:old".to_string()]);
            assert_eq!(
                ranked_target("codex:old", &ranks, models, &BTreeSet::new(), &used,).as_deref(),
                expected
            );
        }
    }
}
