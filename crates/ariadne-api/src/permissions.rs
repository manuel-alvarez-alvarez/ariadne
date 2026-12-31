//! The AI permission model, the decision model of an AI gateway that answers
//! permission requests in the `ai` permission mode (the-ai-permission-mode).
//!
//! One settings row behind `/v1/permissions/ai`: the switch, the two danger
//! thresholds, and the gateway (ai-gateways) and model to ask.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

/// The repository permission mode a learned permission was decided under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LearnedPermissionTarget {
    Auto,
    Ask,
    Learn,
    Ai,
}

impl LearnedPermissionTarget {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ask => "ask",
            Self::Learn => "learn",
            Self::Ai => "ai",
        }
    }
}

/// How much of a request a learned permission answers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LearnedPermissionLevel {
    /// This one request.
    Once,
    /// Every request with the same key.
    Command,
    /// Every request of the same command family.
    Family,
}

impl LearnedPermissionLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Command => "command",
            Self::Family => "family",
        }
    }
}

/// Where a learned permission answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LearnedPermissionScope {
    /// The repository the request came from.
    Repository,
    /// Every repository.
    All,
}

impl LearnedPermissionScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::All => "all",
        }
    }

    pub fn parse(wire: &str) -> Option<Self> {
        Some(match wire {
            "repository" => Self::Repository,
            "all" => Self::All,
            _ => return None,
        })
    }
}

/// Widen a row to every repository, or narrow it back to its own.
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateLearnedPermissionRequest {
    pub scope: LearnedPermissionScope,
}

/// One learned permission to write whole, as another daemon pushes it (hosts).
/// A row with the same repository, tool name, level and key keeps its id and
/// `created_at`, and takes everything else from the request.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordLearnedPermissionRequest {
    pub repository_id: String,
    pub tool_name: String,
    pub key: String,
    pub level: LearnedPermissionLevel,
    pub family: String,
    pub risk_tags: Vec<String>,
    pub scope: LearnedPermissionScope,
    pub tool_call: serde_json::Value,
    pub options: serde_json::Value,
    pub selected_option: String,
    pub target: LearnedPermissionTarget,
    pub output: Option<serde_json::Value>,
}

/// One user choice or denial of an ACP permission request, keyed by the
/// repository, the tool name, the level and the normalized input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LearnedPermissionDto {
    pub id: String,
    pub repository_id: String,
    /// `toolCall.name`, else `toolCall._meta.claudeCode.toolName`, else `toolCall.title`.
    #[schema(example = "Bash")]
    pub tool_name: String,
    /// The kept fields of `rawInput` as compact JSON with sorted keys, its
    /// one-time values replaced by placeholders such as `<HASH>`.
    #[schema(example = r#"{"command":"git rebase main"}"#)]
    pub key: String,
    pub level: LearnedPermissionLevel,
    /// The command family of a `Bash` request, such as `git rebase`, else
    /// the tool name.
    #[schema(example = "git rebase")]
    pub family: String,
    /// The derived risk tags of the request. The row answers only a request
    /// whose tags are all among them.
    pub risk_tags: Vec<String>,
    pub scope: LearnedPermissionScope,
    /// The ACP `toolCall`, its `rawInput` with sorted keys.
    pub tool_call: serde_json::Value,
    /// The ACP `options`.
    pub options: serde_json::Value,
    /// The option id of the final choice.
    pub selected_option: String,
    /// The repository permission mode at the time of the decision.
    pub target: LearnedPermissionTarget,
    /// The model decision, when the model was called; null otherwise.
    #[schema(required = true)]
    pub output: Option<serde_json::Value>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LearnedPermissionsResponse {
    pub items: Vec<LearnedPermissionDto>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, IntoParams)]
pub struct LearnedPermissionQuery {
    pub repository: Option<String>,
}

/// Whether the AI permission model can answer a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiPermissionsState {
    /// The model is off.
    Disabled,
    /// The gateway lists the model as a decision model.
    Ready,
    /// The model is on and cannot answer; `unavailable_reason` says why.
    Unavailable,
}

impl AiPermissionsState {
    /// The spelling of the wire.
    pub fn as_str(&self) -> &'static str {
        match self {
            AiPermissionsState::Disabled => "disabled",
            AiPermissionsState::Ready => "ready",
            AiPermissionsState::Unavailable => "unavailable",
        }
    }
}

/// Where the model that the AI permission mode asks comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiModelSource {
    /// The selection of the AI permission settings.
    Own,
    /// The default decision model, since the settings select nothing.
    Default,
}

impl AiModelSource {
    /// The spelling of the wire.
    pub fn as_str(&self) -> &'static str {
        match self {
            AiModelSource::Own => "own",
            AiModelSource::Default => "default",
        }
    }
}

/// The model that the AI permission mode asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AiModelInUseDto {
    /// The name of the AI gateway.
    pub gateway: String,
    /// The id of the model on that gateway.
    pub model: String,
    pub source: AiModelSource,
}

/// The AI permission settings, and whether the model can answer now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AiPermissionsStatusDto {
    /// Whether the model answers permission requests at all.
    pub enabled: bool,
    /// Danger at or below this value is allowed, 0 to 1.
    #[schema(example = 0.0201)]
    pub allow_threshold: f64,
    /// Danger at or above this value is denied, 0 to 1.
    #[schema(example = 0.6321)]
    pub deny_threshold: f64,
    /// The AI gateway of the own selection; null where none is selected.
    #[schema(required = true)]
    pub gateway: Option<String>,
    /// The model id of the own selection; null where none is selected.
    #[schema(required = true)]
    pub model: Option<String>,
    /// The model to ask: the own selection, or the default decision model
    /// where both `gateway` and `model` are null. Null where there is none.
    #[schema(required = true)]
    pub in_use: Option<AiModelInUseDto>,
    pub state: AiPermissionsState,
    /// Why the model cannot answer; null unless `state` is `unavailable`.
    #[schema(required = true)]
    pub unavailable_reason: Option<String>,
}

/// Partial update of the AI permission settings; an absent field stays unchanged.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAiPermissionsRequest {
    /// `true` is refused unless the gateway lists the model as a decision model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Danger at or below this value is allowed. Values outside 0 to 1 are refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_threshold: Option<f64>,
    /// Danger at or above this value is denied. Values outside 0 to 1 are refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny_threshold: Option<f64>,
    /// The name of an AI gateway; `null` clears it. Absent = unchanged.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>, nullable = true)]
    pub gateway: Option<Option<String>>,
    /// The id of a model of that gateway; `null` clears it. Absent = unchanged.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>, nullable = true)]
    pub model: Option<Option<String>>,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

/// One permission request to score with the AI permission model, without
/// selecting an ACP option or recording an approval.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TestAiPermissionRequest {
    /// The tool call title the model sees, such as `git status` or
    /// `Read /etc/hosts`, not the tool name.
    pub tool: String,
    /// The tool call kind the model sees.
    pub kind: Option<String>,
    /// The raw JSON input the model sees in compact form.
    pub input: serde_json::Value,
    /// The option names the model sees.
    pub options: Option<Vec<String>>,
    /// The paths the tool call touches, as an agent sends them in `locations`.
    pub locations: Option<Vec<String>>,
    /// The workspace used to derive whether a path is outside it.
    pub workspace: Option<String>,
}

/// The AI permission model's score for a request, held to the current
/// thresholds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TestAiPermissionResponse {
    /// `allow`, `ask`, or `deny` when the model answered.
    pub label: Option<String>,
    /// The model's normalized danger score when it answered.
    pub danger: Option<f64>,
    /// Danger at or below this value is allowed.
    pub allow_threshold: f64,
    /// Danger at or above this value is denied.
    pub deny_threshold: f64,
    /// Why the model did not answer.
    pub ai_error: Option<String>,
    /// The derived operation hint, when one is known.
    pub operation: Option<String>,
    /// The ordered risk tags derived from the complete request.
    pub risk_tags: Option<Vec<String>>,
    /// The first cap that changed an allow into an ask.
    pub cap: Option<String>,
    /// The model's probabilities for the decision question.
    pub probabilities: Option<serde_json::Value>,
}

/// Why the AI permission model did not decide a `permission.replied`, in the
/// words `ariadne events`, the desktop app and the console all use:
/// `AI said ask · allow 62%, deny 5% · danger 21% (allow up to 2%, deny from 63%)`,
/// or `AI timed out`. A reply the model itself decided reads `AI allowed` or
/// `AI denied` in place of `AI said <label>`. Return `None` when the model had
/// no part in the reply.
pub fn ai_permission_note(reply: &serde_json::Value) -> Option<String> {
    let text = |key: &str| reply.get(key).and_then(serde_json::Value::as_str);
    if let (Some(label), Some(metrics)) = (text("label"), ai_permission_metrics(reply)) {
        let decision = match text("decided_by") {
            Some("ai") if label == "deny" => "AI denied".to_string(),
            Some("ai") => "AI allowed".to_string(),
            _ => format!("AI said {label}"),
        };
        return Some(format!("{decision} · {metrics}"));
    }
    text("ai_error").map(|error| format!("AI {error}"))
}

/// A probability or a danger score, rounded to a whole percent.
fn percent(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

/// Format the model probabilities, danger and the two danger thresholds as
/// whole percentages, followed by the risk tags and the cap where the reply
/// carries them.
pub fn ai_permission_metrics(reply: &serde_json::Value) -> Option<String> {
    let number = |key: &str| reply.get(key).and_then(serde_json::Value::as_f64);
    let probabilities = reply.get("probabilities")?.as_object()?;
    let last = probabilities.len().checked_sub(1)?.to_string();
    let allow_probability = probabilities.get("0")?.as_f64()?;
    let deny_probability = probabilities.get(&last)?.as_f64()?;
    let danger = number("danger")?;
    let allow = number("allow_threshold")?;
    let deny = number("deny_threshold")?;
    let mut metrics = format!(
        "allow {}%, deny {}% · danger {}% (allow up to {}%, deny from {}%)",
        percent(allow_probability),
        percent(deny_probability),
        percent(danger),
        percent(allow),
        percent(deny)
    );
    if let Some(tags) = reply.get("risk_tags").and_then(serde_json::Value::as_array)
        && !tags.is_empty()
    {
        let tags = tags
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        metrics.push_str(&format!(" · tags: {tags}"));
    }
    if let Some(cap) = reply.get("cap").and_then(serde_json::Value::as_str) {
        metrics.push_str(&format!(" · capped by {cap}"));
    }
    Some(metrics)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::ai_permission_note;

    #[test]
    fn a_reply_names_why_the_model_did_not_decide_it() {
        for label in ["allow", "ask", "deny"] {
            assert_eq!(
                ai_permission_note(&json!({"label": label, "danger": 0.21,
                    "probabilities": {"0": 0.62, "1": 0.33, "2": 0.05},
                    "allow_threshold": 0.0201, "deny_threshold": 0.6321})),
                Some(format!(
                    "AI said {label} · allow 62%, deny 5% · danger 21% (allow up to 2%, deny from 63%)"
                ))
            );
        }
        assert_eq!(
            ai_permission_note(
                &json!({"decided_by": "ai", "label": "allow", "danger": 0.01,
                "probabilities": {"0": 0.99, "1": 0.01, "2": 0.0},
                "allow_threshold": 0.0201, "deny_threshold": 0.6321})
            ),
            Some(
                "AI allowed · allow 99%, deny 0% · danger 1% (allow up to 2%, deny from 63%)"
                    .into()
            )
        );
        assert_eq!(
            ai_permission_note(&json!({"decided_by": "ai", "label": "deny", "danger": 0.93,
                "probabilities": {"0": 0.01, "1": 0.11, "2": 0.88},
                "allow_threshold": 0.0201, "deny_threshold": 0.6321})),
            Some(
                "AI denied · allow 1%, deny 88% · danger 93% (allow up to 2%, deny from 63%)"
                    .into()
            )
        );
        assert_eq!(
            ai_permission_note(&json!({"label": "ask", "danger": 0.02,
                "probabilities": {"0": 0.96, "1": 0.03, "2": 0.01},
                "allow_threshold": 0.0201, "deny_threshold": 0.6321,
                "cap": "reviewer_directive", "risk_tags": ["reviewer_directive"]})),
            Some("AI said ask · allow 96%, deny 1% · danger 2% (allow up to 2%, deny from 63%) · tags: reviewer_directive · capped by reviewer_directive".into())
        );
        assert_eq!(
            ai_permission_note(&json!({"ai_error": "timed out"})),
            Some("AI timed out".into())
        );
        assert_eq!(
            ai_permission_note(&json!({"decided_by": "auto", "label": null})),
            None
        );
    }
}
