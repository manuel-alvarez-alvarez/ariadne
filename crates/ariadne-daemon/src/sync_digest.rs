//! The digest of the settings a source syncs to this daemon (daemon-link,
//! "Digest route", "Digest of all items"). A host answers it from its own
//! state, and a source computes the same digest of each item it would push, so
//! the two compare by key.

use std::collections::BTreeMap;

use ariadne_api::agents::AgentSetEntryDto;
use ariadne_api::ai_gateways::DecisionModelDto;
use ariadne_api::hosts::{PortableAgentDto, PortableConfigDto, SkippedAgentDto, SyncDigestDto};
use ariadne_api::permissions::LearnedPermissionDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::skills::SkillFile;
use ariadne_store::Store;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::http::convert::{
    dashboard_dto, learned_permission_dto, repository_dto, skill_dto, workflow_dto,
};

/// The format of the digests this daemon answers and knows.
pub(crate) const FORMAT: u32 = 3;

/// `value` as JSON with sorted object keys and no white space.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            out.push('{');
            for (at, key) in keys.into_iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                canonical(&fields[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The lowercase hex SHA-256 of the canonical JSON of `value`.
pub(crate) fn of(value: &Value) -> String {
    let mut text = String::new();
    canonical(value, &mut text);
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn to_value(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The digest of the whole: the keys and the digests in key order.
pub(crate) fn overall(items: &BTreeMap<String, String>) -> String {
    let mut hash = Sha256::new();
    for (key, digest) in items {
        hash.update(key.as_bytes());
        hash.update([0]);
        hash.update(digest.as_bytes());
        hash.update(*b"\n");
    }
    hex::encode(hash.finalize())
}

/// A digest answer for `items`.
pub(crate) fn answer(items: BTreeMap<String, String>) -> SyncDigestDto {
    SyncDigestDto {
        format: FORMAT,
        digest: overall(&items),
        items,
    }
}

/// A shipped skill at its default is digested as that plus its files, so a
/// reset agrees with the host whatever version its default is.
pub(crate) fn skill(skill: &ariadne_api::skills::SkillDto, files: &[SkillFile]) -> String {
    let mut files: Vec<Value> = files
        .iter()
        .map(|file| {
            json!({
                "path": file.path,
                "sha256": hex::encode(Sha256::digest(&file.bytes)),
                "executable": file.executable,
            })
        })
        .collect();
    files.sort_by_key(|file| file["path"].as_str().unwrap_or_default().to_string());
    if skill.builtin && skill.document_is_default {
        of(&json!({"default": true, "files": files}))
    } else {
        of(&json!({"document": skill.document, "files": files}))
    }
}

pub(crate) fn workflow(document: &str) -> String {
    of(&json!({"document": document}))
}

pub(crate) fn repository(repository: &RepositoryDto) -> String {
    let mut value = json!({
        "default_workflow": repository.default_workflow,
        "description": repository.description.clone().unwrap_or_default(),
        "permission_mode": to_value(&repository.permission_mode),
        "landing": to_value(&repository.landing),
        "specification": to_value(&repository.specification),
        "base_branch": repository.base_branch,
        "forge_enabled": repository.forge.as_ref().map(|forge| forge.enabled),
        "forge_webhook": repository.forge.as_ref().map(|forge| forge.webhook_enabled),
        "forge_poll_interval_minutes": repository
            .forge
            .as_ref()
            .and_then(|forge| forge.poll_interval_minutes),
    });
    // Present only where on, so the digest of an off setting stays what a
    // host that predates the setting computes.
    if repository.auto_merge {
        value["auto_merge"] = json!(true);
    }
    of(&value)
}

/// The key of a learned permission on the host repository `host_repository`.
pub(crate) fn learned_key(host_repository: &str, row: &LearnedPermissionDto) -> String {
    let level = to_value(&row.level);
    format!(
        "learned:{host_repository}:{}:{}:{}",
        row.tool_name,
        level.as_str().unwrap_or_default(),
        row.key
    )
}

pub(crate) fn learned(row: &LearnedPermissionDto) -> String {
    of(&json!({
        "family": row.family,
        "risk_tags": row.risk_tags,
        "scope": to_value(&row.scope),
        "tool_call": row.tool_call,
        "options": row.options,
        "selected_option": row.selected_option,
        "target": to_value(&row.target),
        "output": row.output,
    }))
}

pub(crate) fn ai(settings: &ariadne_store::AiPermissionSettings) -> String {
    of(&json!({
        "enabled": settings.enabled,
        "allow_threshold": settings.allow_threshold,
        "deny_threshold": settings.deny_threshold,
        "gateway": settings.gateway,
        "model": settings.model,
    }))
}

/// The portable fields of `config` that the source manages: each field but
/// the agents, then each agent's id and optional icon, and the flags of each
/// flag entry. No `command`: a host keeps its own (hosts, "Precedence of a
/// worker command").
pub(crate) fn config(config: &PortableConfigDto) -> String {
    let mut fields = to_value(config);
    if let Some(fields) = fields.as_object_mut() {
        fields.remove("acp_agents");
        fields.remove("agent_flags");
    }
    let mut agents: Vec<(&str, Option<&str>)> = config
        .acp_agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent.icon.as_deref()))
        .collect();
    agents.sort();
    fields["agents"] = Value::Array(
        agents
            .into_iter()
            .map(|(id, icon)| json!({"id": id, "icon": icon}))
            .collect(),
    );
    fields["flags"] = to_value(&config.agent_flags);
    of(&fields)
}

pub(crate) fn model_rank(rank: &impl Serialize) -> String {
    of(&json!({"rank": to_value(rank)}))
}

pub(crate) fn model_disabled() -> String {
    of(&json!({"disabled": true}))
}

/// A shipped dashboard at its default is digested as that, so a reset
/// agrees with the host whatever version its default is.
pub(crate) fn dashboard(dashboard: &ariadne_api::dashboards::DashboardDto) -> String {
    if dashboard.builtin && dashboard.document_is_default {
        of(&json!({"default": true}))
    } else {
        of(&json!({"document": dashboard.document}))
    }
}

pub(crate) fn tunnel(enabled: bool) -> String {
    of(&json!({"enabled": enabled}))
}

pub(crate) fn ai_gateway(gateway: &ariadne_store::StoredAiGateway) -> String {
    of(&json!({"base_url": gateway.base_url, "api_key": gateway.api_key}))
}

/// The coding models of a gateway, in order (ai-gateways). Its own item, so a
/// host that lacks the route still agrees on the gateway.
pub(crate) fn coding_models(gateway: &ariadne_store::StoredAiGateway) -> String {
    of(&json!({"models": gateway.coding_models}))
}

pub(crate) fn decision_model(selection: &DecisionModelDto) -> String {
    of(&to_value(selection))
}

/// The ids and the versions of a set of agents, in any order (agent-install,
/// "Digest item of the set").
pub(crate) fn agent_set<'a>(agents: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    of(&json!(agents.collect::<BTreeMap<&str, &str>>()))
}

/// What a worker keeps of the last accepted `PUT /v1/config/sync`: the ids
/// of its agents and of its flag entries. The digest of `config` covers
/// those and no worker-only entry (daemon-link, "Digest of the configuration").
#[derive(Debug, Default, Serialize, serde::Deserialize)]
pub(crate) struct Managed {
    pub(crate) agents: Vec<String>,
    pub(crate) flags: Vec<String>,
    #[serde(default)]
    pub(crate) skipped_agents: Vec<SkippedAgentDto>,
    #[serde(default)]
    pub(crate) skipped_icons: BTreeMap<String, String>,
}

const MANAGED: &str = "portable-managed.json";

impl Managed {
    pub(crate) fn of(body: &PortableConfigDto) -> Self {
        Self {
            agents: body.acp_agents.iter().map(|a| a.id.clone()).collect(),
            flags: body.agent_flags.keys().cloned().collect(),
            skipped_agents: Vec::new(),
            skipped_icons: BTreeMap::new(),
        }
    }

    pub(crate) fn save(&self, root: &std::path::Path) -> anyhow::Result<()> {
        let mut staged = tempfile::NamedTempFile::new_in(root)?;
        std::io::Write::write_all(&mut staged, &serde_json::to_vec(self)?)?;
        staged.persist(root.join(MANAGED))?;
        Ok(())
    }

    pub(crate) fn load(root: &std::path::Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(root.join(MANAGED)).ok()?).ok()
    }
}

/// This daemon's digest.
pub(crate) async fn host_digest(cfg: &Config, store: &Store) -> Result<SyncDigestDto, String> {
    let local = |error: ariadne_store::StoreError| error.to_string();
    let mut items = BTreeMap::new();
    for row in store.list_skills().await.map_err(local)? {
        let dto = skill_dto(row);
        let files = {
            let _guard = crate::agents::SKILLS_SYNC_LOCK.lock().await;
            crate::skill_bundle::snapshot(&cfg.skills_dir.join(&dto.name))
        };
        // A skill whose files cannot be read has no key: its source pushes it.
        if let Ok(files) = files {
            items.insert(format!("skill:{}", dto.name), skill(&dto, &files));
        }
    }
    for row in store.list_workflows().await.map_err(local)? {
        let dto = workflow_dto(row);
        items.insert(format!("workflow:{}", dto.name), workflow(&dto.document));
    }
    for row in store.list_repositories().await.map_err(local)? {
        let dto = repository_dto(row);
        items.insert(format!("repository:{}", dto.id), repository(&dto));
    }
    for row in store.list_learned_permissions(None).await.map_err(local)? {
        let dto = learned_permission_dto(row);
        items.insert(learned_key(&dto.repository_id, &dto), learned(&dto));
    }
    for (id, rank) in store.model_ranks().await.map_err(local)? {
        items.insert(format!("model_rank:{id}"), model_rank(&rank));
    }
    for id in store.disabled_models().await.map_err(local)? {
        items.insert(format!("model_disabled:{id}"), model_disabled());
    }
    for row in store.list_dashboards().await.map_err(local)? {
        let dto = dashboard_dto(row);
        items.insert(format!("dashboard:{}", dto.name), dashboard(&dto));
    }
    let tunnel_enabled = store.forge_settings().await.map_err(local)?.tunnel_enabled;
    items.insert("tunnel".into(), tunnel(tunnel_enabled));
    for row in store.list_ai_gateways().await.map_err(local)? {
        items.insert(format!("ai_gateway:{}", row.name), ai_gateway(&row));
        items.insert(format!("coding_models:{}", row.name), coding_models(&row));
    }
    let selection = store.default_decision_model().await.map_err(local)?.into();
    items.insert("decision_model".into(), decision_model(&selection));
    if let Some(set) = store.synced_agent_set().await.map_err(local)?
        && let Ok(agents) = serde_json::from_str::<Vec<AgentSetEntryDto>>(&set)
    {
        let agents = agents.iter().map(|a| (a.id.as_str(), a.version.as_str()));
        items.insert("acp_agents".into(), agent_set(agents));
    }
    let settings = store.ai_permission_settings().await.map_err(local)?;
    items.insert("ai".into(), ai(&settings));
    if let Some(managed) = Managed::load(&cfg.root) {
        let mut applied = cfg.live_settings();
        let icons: BTreeMap<String, Option<String>> = applied
            .acp_agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.icon.clone()))
            .collect();
        applied.acp_agents = managed
            .agents
            .iter()
            .map(|id| PortableAgentDto {
                id: id.clone(),
                command: Vec::new(),
                icon: icons.get(id).cloned().flatten(),
            })
            .collect();
        let path = std::env::var_os("PATH").unwrap_or_default();
        applied.acp_agents.extend(
            managed
                .skipped_agents
                .iter()
                .filter(|agent| {
                    !icons.contains_key(&agent.id)
                        && ariadne_core::probe::which(&path, &agent.command).is_none()
                })
                .map(|agent| PortableAgentDto {
                    id: agent.id.clone(),
                    command: Vec::new(),
                    icon: managed.skipped_icons.get(&agent.id).cloned(),
                }),
        );
        applied.agent_flags.clear();
        for row in store.list_agent_configs().await.map_err(local)? {
            if managed.flags.contains(&row.agent_id) {
                applied
                    .agent_flags
                    .insert(row.agent_id.clone(), row.extra_flags());
            }
        }
        items.insert("config".into(), config(&applied));
    }
    Ok(answer(items))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_api::hosts::HostLimitsDto;

    fn sample_config(agents: Vec<PortableAgentDto>) -> PortableConfigDto {
        PortableConfigDto {
            delete_merged_branches: true,
            delete_merged_worktrees: true,
            auto_switch: true,
            exhausted_patterns: Vec::new(),
            log_filter: "info".into(),
            telemetry_samples_days: 7,
            telemetry_logs_days: 7,
            telemetry_rollups_days: 30,
            acp_registry_url: "https://example.com/registry.json".into(),
            acp_agents: agents,
            agent_flags: BTreeMap::new(),
            host_limits: HostLimitsDto::default(),
            host_agent_limit: None,
            ai_failure_diagnosis: false,
        }
    }

    #[test]
    fn config_digest_changes_when_only_an_agent_icon_changes() {
        let without_icon = sample_config(vec![PortableAgentDto {
            id: "my-agent".into(),
            command: vec!["/a/bin/agent".into()],
            icon: None,
        }]);
        let first_icon = sample_config(vec![PortableAgentDto {
            id: "my-agent".into(),
            command: vec!["/b/bin/agent".into()],
            icon: Some("https://example.com/one.svg".into()),
        }]);
        let second_icon = sample_config(vec![PortableAgentDto {
            id: "my-agent".into(),
            command: vec!["/b/bin/agent".into()],
            icon: Some("https://example.com/two.svg".into()),
        }]);
        let same_icon_other_command = sample_config(vec![PortableAgentDto {
            id: "my-agent".into(),
            command: vec!["/c/bin/agent".into()],
            icon: Some("https://example.com/one.svg".into()),
        }]);

        assert_ne!(config(&without_icon), config(&first_icon));
        assert_ne!(config(&first_icon), config(&second_icon));
        assert_eq!(config(&first_icon), config(&same_icon_other_command));
    }
}
