//! The watchdog line of the report (042, rule 105).
//!
//! It is read off the daemon's own setting and model catalog, so it says what
//! the daemon would do, not what this shell guesses. It warns and never
//! fails: a watchdog that does not run leaves each incident to the backstop
//! of the user, so nothing stops working.

use ariadne_api::attention::AttentionItemDto;
use ariadne_api::models::ModelDto;
use ariadne_api::watchdog::WatchdogDto;

use super::Check;

const NAME: &str = "watchdog";
const SET_HINT: &str =
    "ariadne watchdog set --model AGENT:MODEL, then read the model list with ariadne models ls";

/// The line for a daemon whose setting or model catalog could not be read:
/// the report says so, and never reads that as a watchdog that is off.
pub(super) fn unreadable(error: &str) -> Check {
    Check::warn(NAME, format!("could not read the watchdog: {error}"))
        .hint("ariadne watchdog show prints the daemon's answer")
}

/// The check for one daemon, from its setting, its catalog and the id of the
/// attention item that names a failure of the incident code, when one stands.
pub(super) fn watchdog(
    setting: &WatchdogDto,
    catalog: &[ModelDto],
    items: &[AttentionItemDto],
) -> Check {
    if !setting.enabled {
        return Check::ok(NAME, "off");
    }
    let Some(model) = setting.model.as_deref() else {
        return Check::warn(NAME, "on, with no model selected").hint(SET_HINT);
    };
    match catalog.iter().find(|entry| entry.id == model) {
        None => {
            return Check::warn(
                NAME,
                format!("the catalog no longer lists the model {model}"),
            )
            .hint(SET_HINT);
        }
        Some(entry) if !entry.enabled => {
            return Check::warn(NAME, format!("the model {model} is off in the catalog"))
                .hint(SET_HINT);
        }
        Some(_) => {}
    }
    match setting.state.as_str() {
        "given_up" => Check::warn(
            NAME,
            format!("given up: the session cannot start or keeps stalling on {model}"),
        )
        .hint("ariadne watchdog attach, or turn the watchdog off and on"),
        "exhausted" => Check::warn(
            NAME,
            format!("exhausted: the model {model} has no quota left"),
        )
        .hint("select another model with ariadne watchdog set --model AGENT:MODEL"),
        _ => match items
            .iter()
            .find(|item| item.id == "watchdog:incident_code")
        {
            Some(item) => {
                Check::warn(NAME, item.summary.clone()).hint(item.required_action.clone())
            }
            None => Check::ok(NAME, format!("{} on {model}", setting.state)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::doctor::Status;

    fn setting(enabled: bool, model: Option<&str>, state: &str) -> WatchdogDto {
        WatchdogDto {
            enabled,
            model: model.map(Into::into),
            effort: None,
            held_wait_secs: 600,
            state: state.into(),
            session_id: None,
            open_incidents: 0,
        }
    }

    fn entry(id: &str, enabled: bool) -> ModelDto {
        ModelDto {
            id: id.into(),
            agent_id: "claude-acp".into(),
            description: None,
            efforts: vec![],
            enabled,
            rank: None,
        }
    }

    /// Rule 105: only a watchdog that is on and sound is `ok`, and no
    /// failure of it fails the report.
    #[test]
    fn the_watchdog_line_warns_and_never_fails() {
        let catalog = [
            entry("claude-acp:opus", true),
            entry("claude-acp:off", false),
        ];
        let run = |s: WatchdogDto| watchdog(&s, &catalog, &[]);
        let cases = [
            (setting(false, None, "off"), Status::Ok, "off"),
            (setting(true, None, "off"), Status::Warn, "no model"),
            (
                setting(true, Some("x:gone"), "running"),
                Status::Warn,
                "no longer lists",
            ),
            (
                setting(true, Some("claude-acp:off"), "running"),
                Status::Warn,
                "off in the catalog",
            ),
            (
                setting(true, Some("claude-acp:opus"), "given_up"),
                Status::Warn,
                "given up",
            ),
            (
                setting(true, Some("claude-acp:opus"), "exhausted"),
                Status::Warn,
                "exhausted",
            ),
            (
                setting(true, Some("claude-acp:opus"), "running"),
                Status::Ok,
                "running on claude-acp:opus",
            ),
        ];
        for (input, status, text) in cases {
            let check = run(input);
            assert_eq!(check.status, status, "{}", check.detail);
            assert!(check.detail.contains(text), "{}", check.detail);
            assert_ne!(check.status, Status::Fail);
        }
        let check = unreadable("connection refused");
        assert_eq!(check.status, Status::Warn);
        assert!(
            check.detail.contains("connection refused"),
            "{}",
            check.detail
        );
    }
}
