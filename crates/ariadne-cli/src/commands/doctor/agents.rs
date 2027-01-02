//! The agents a session can run on, and the environment the daemon launches
//! them from.
//!
//! Which agents there are is the daemon's ACP registry, and whether each one
//! can run a session is what discovery measured of it — which is why this
//! half of the report is read off the daemon rather than off this shell.

use ariadne_api::agents::{AcpAgentDto, AcpAgentStatus};
use ariadne_api::doctor::DaemonReportDto;
use ariadne_api::permissions::{AiModelSource, AiPermissionsState, AiPermissionsStatusDto};

use super::Check;
use super::checks::{THERE, forge_check, node_check, required_tool, runs_openspec};

/// The daemon's last probe result for each installed or configured agent,
/// each agent that work is pinned to and that is not installed — and,
/// where none of them is ready, the failure that says no session can be
/// spawned at all.
///
/// Only one ready agent is needed to run sessions, so a rejected one is a
/// warning: it matters only to work pinned to it.
pub(super) fn acp_agents(agents: &[AcpAgentDto]) -> Vec<Check> {
    let mut checks: Vec<Check> = agents
        .iter()
        .filter(|agent| agent.pinned || agent.status != AcpAgentStatus::NotInstalled)
        .map(|agent| match agent.status {
            AcpAgentStatus::NotInstalled => Check::warn(
                agent.id.clone(),
                "not installed, and an unfinished goal or task is pinned to it",
            )
            .hint(format!("run `ariadne agent install {}`", agent.id)),
            AcpAgentStatus::Rejected => Check::warn(
                agent.id.clone(),
                format!(
                    "rejected: {}; {}",
                    agent
                        .rejection_reason
                        .as_deref()
                        .unwrap_or("unknown reason"),
                    acp_capabilities(agent)
                ),
            ),
            AcpAgentStatus::Ready if agent.degraded.is_empty() => {
                Check::ok(agent.id.clone(), acp_capabilities(agent))
            }
            AcpAgentStatus::Ready => Check::warn(
                agent.id.clone(),
                format!(
                    "{}; degraded: {}",
                    acp_capabilities(agent),
                    agent
                        .degraded
                        .iter()
                        .map(|gap| match gap {
                            ariadne_api::agents::AcpDegradation::NoEfforts => "no efforts",
                            ariadne_api::agents::AcpDegradation::NoRestartResume => {
                                "no restart resume"
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
        })
        .collect();
    if !agents
        .iter()
        .any(|agent| agent.status == AcpAgentStatus::Ready)
    {
        checks.push(Check::fail("any agent", "no ACP agent is ready").hint(
            "run `ariadne agent ls --available`, then `ariadne agent install <id>`, or add \
                 an [[acp_agents]] entry to config.toml — sessions cannot be spawned without one",
        ));
    }
    checks
}

fn acp_capabilities(agent: &AcpAgentDto) -> String {
    let yes_no = |available| if available { "yes" } else { "no" };
    let capabilities = &agent.capabilities;
    format!(
        "stdio {}; version 1 {}; new {}; model {}; thought level {}; load {}",
        yes_no(capabilities.stdio),
        yes_no(capabilities.protocol_v1),
        yes_no(capabilities.session_new),
        yes_no(capabilities.model),
        yes_no(capabilities.thought_level),
        yes_no(capabilities.session_load),
    )
}

/// The daemon's own environment, or the absence of one.
///
/// `ai_permissions` is `None` on the same daemon-unreachable path as `daemon`, so its
/// check is added only where there is one to add — the fallback the caller
/// takes for `daemon` covers it either way.
pub(super) fn daemon_environment(
    daemon: Option<&DaemonReportDto>,
    ai_permissions: Option<&AiPermissionsStatusDto>,
) -> Vec<Check> {
    let Some(daemon) = daemon else {
        return vec![
            Check::fail(
                "daemon environment",
                "not reported — the daemon did not answer",
            )
            .hint("start it (`ariadne daemon start`) and run doctor again"),
        ];
    };

    let mut checks = vec![Check::ok(
        "PATH",
        daemon.path.clone().unwrap_or_else(|| "unset".to_string()),
    )];

    if let Some(place) = &daemon.place {
        let detail = format!("{}: {}", place.name, place.reason);
        checks.push(if place.available {
            Check::ok("session place", detail)
        } else {
            Check::fail("session place", detail)
        });
    }

    // A forge CLI is judged by the same two questions wherever it is reported
    // from, and neither of them stops a session being spawned.
    checks.extend(daemon.tools.iter().map(|tool| {
        if runs_openspec(&tool.name) {
            return node_check(tool, THERE);
        }
        match tool.authenticated.is_some() || tool.name == "gh" {
            true => forge_check(tool, THERE),
            false => required_tool(tool, THERE),
        }
    }));

    let db = &daemon.db;
    checks.push(match (db.exists, db.writable) {
        (true, true) => Check::ok("database", db.path.clone()),
        // Not there yet is ordinary: the daemon creates it on its first
        // write, and `writable` already said the directory takes it.
        (false, true) => Check::warn("database", format!("{} does not exist yet", db.path)),
        (true, false) => Check::fail("database", format!("{} is not writable", db.path))
            .hint("the daemon cannot record anything it does"),
        (false, false) => Check::fail("database", format!("{} cannot be created", db.path))
            .hint("the daemon has no database and cannot write one"),
    });

    let root = &daemon.worktree_root;
    checks.push(match (root.exists, root.writable) {
        (true, true) => Check::ok("worktree root", root.path.clone()),
        (false, _) => Check::fail("worktree root", format!("{} does not exist", root.path))
            .hint("task worktrees are created there; check worktree_root in config.toml"),
        (true, false) => Check::fail(
            "worktree root",
            format!("{} is not writable by the daemon", root.path),
        )
        .hint(
            "the daemon needs write and search permission there — check its owner, \
             its mode, and whether the filesystem is read-only",
        ),
    });
    if let Some(ai_permissions) = ai_permissions {
        checks.push(ai_permissions_check(ai_permissions));
    }
    checks
}

/// Whether the AI permission model can answer — never a failure, since `ai` is one
/// permission mode among four and nothing else depends on it.
fn ai_permissions_check(status: &AiPermissionsStatusDto) -> Check {
    match status.state {
        AiPermissionsState::Disabled => Check::ok("ai permissions", "disabled"),
        AiPermissionsState::Ready => {
            // A daemon that reports no model in use has only its own selection.
            let used = status.in_use.as_ref();
            let model = used.map_or(status.model.as_deref(), |used| Some(&used.model));
            let gateway = used.map_or(status.gateway.as_deref(), |used| Some(&used.gateway));
            let default = match used.map(|used| used.source) {
                Some(AiModelSource::Default) => ", the default decision model",
                _ => "",
            };
            Check::ok(
                "ai permissions",
                format!(
                    "ready, {} on {}{default}",
                    model.unwrap_or("no model"),
                    gateway.unwrap_or("no gateway")
                ),
            )
        }
        AiPermissionsState::Unavailable => Check::warn(
            "ai permissions",
            format!(
                "unavailable: {}",
                status
                    .unavailable_reason
                    .as_deref()
                    .unwrap_or("unknown reason")
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_api::agents::{AcpAgentSource, AcpCapabilitiesDto, AcpDegradation};
    use ariadne_api::doctor::PathStateDto;
    use ariadne_api::permissions::AiModelInUseDto;

    use super::super::Status;
    use super::super::tests::{binary, by_name};

    fn agent(id: &str, status: AcpAgentStatus) -> AcpAgentDto {
        AcpAgentDto {
            id: id.into(),
            command: vec![id.into()],
            source: AcpAgentSource::Registry,
            status,
            capabilities: AcpCapabilitiesDto::default(),
            degraded: Vec::new(),
            rejection_reason: None,
            icon: None,
            name: id.into(),
            description: None,
            kind: None,
            index_version: None,
            install: None,
            upgrade_version: None,
            pinned: false,
            operation: None,
        }
    }

    #[test]
    fn acp_probe_results_show_rejections_and_gaps() {
        let capabilities = AcpCapabilitiesDto {
            stdio: true,
            protocol_v1: true,
            session_new: true,
            model: true,
            thought_level: false,
            session_load: false,
        };
        let rejected = AcpAgentDto {
            capabilities: capabilities.clone(),
            rejection_reason: Some("model option is missing".into()),
            ..agent("broken", AcpAgentStatus::Rejected)
        };
        let degraded = AcpAgentDto {
            capabilities,
            degraded: vec![AcpDegradation::NoEfforts, AcpDegradation::NoRestartResume],
            ..agent("limited", AcpAgentStatus::Ready)
        };

        let checks = acp_agents(&[rejected, degraded]);
        assert!(checks[0].detail.contains("model option is missing"));
        assert!(checks[0].detail.contains("thought level no"));
        assert!(checks[1].detail.contains("no efforts"));
        assert!(checks[1].detail.contains("no restart resume"));
    }

    /// A registry with no ready agent is a failure: nothing can be spawned.
    /// One ready agent is enough, and a rejected one beside it is a warning.
    /// The advice names the commands that list the agents of the ACP registry
    /// and install one.
    #[test]
    fn no_ready_agent_fails_the_report_and_one_is_enough() {
        let checks = acp_agents(&[agent("gone", AcpAgentStatus::Rejected)]);
        let none = by_name(&checks, "any agent");
        assert_eq!(none.status, Status::Fail);
        let hint = none.hint.as_deref().unwrap();
        assert!(hint.contains("ariadne agent ls --available"), "{hint}");
        assert!(hint.contains("ariadne agent install <id>"), "{hint}");

        let checks = acp_agents(&[
            agent("gone", AcpAgentStatus::Rejected),
            agent("here", AcpAgentStatus::Ready),
        ]);
        assert_eq!(by_name(&checks, "gone").status, Status::Warn);
        assert_eq!(by_name(&checks, "here").status, Status::Ok);
        assert!(checks.iter().all(|check| check.name != "any agent"));
    }

    /// The same questions asked of the daemon's own environment, which is the
    /// answer that decides: the daemon is what spawns a session and polls a
    /// published request, and its PATH is not this shell's. A daemon that
    /// never answered still gets a section, and it is a failure.
    #[test]
    fn the_daemon_report_is_read_for_its_tools_the_same_way() {
        let there = |path: &str| PathStateDto {
            path: path.into(),
            exists: true,
            writable: true,
        };
        let daemon = DaemonReportDto {
            place: Some(ariadne_api::doctor::PlaceDto {
                name: "tmux".into(),
                reason: "herdr was not found; tmux is available".into(),
                available: true,
            }),
            version: "0.0.0".into(),
            path: Some("/usr/bin".into()),
            home: "/home/me/.ariadne".into(),
            socket_path: "/home/me/.ariadne/ariadned.sock".into(),
            acp_agents: Vec::new(),
            tools: vec![binary("git", false, None), binary("gh", true, Some(false))],
            db: there("/home/me/.ariadne/ariadne.db"),
            worktree_root: there("/home/me/.ariadne/worktrees"),
        };
        let ai_permissions = ai_permissions_status(AiPermissionsState::Ready);
        let checks = daemon_environment(Some(&daemon), Some(&ai_permissions));
        // Without git the daemon spawns nothing at all: that is a failure. A
        // forge CLI is never one, however it is missing.
        assert_eq!(by_name(&checks, "git").status, Status::Fail);
        assert_eq!(by_name(&checks, "gh").status, Status::Warn);
        assert!(by_name(&checks, "gh").detail.contains("not signed in"));
        assert_eq!(by_name(&checks, "ai permissions").status, Status::Ok);
        assert_eq!(
            by_name(&checks, "session place").detail,
            "tmux: herdr was not found; tmux is available"
        );

        let checks = daemon_environment(None, None);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, Status::Fail);
        assert!(checks[0].hint.is_some());
    }

    fn ai_permissions_status(state: AiPermissionsState) -> AiPermissionsStatusDto {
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

    /// The three states of the model, none of them a failure: `ai` is one
    /// permission mode among four.
    #[test]
    fn ai_permissions_reports_its_three_states_and_never_fails() {
        assert_eq!(
            ai_permissions_check(&ai_permissions_status(AiPermissionsState::Disabled)).detail,
            "disabled"
        );
        let ready = ai_permissions_check(&ai_permissions_status(AiPermissionsState::Ready));
        assert_eq!(ready.status, Status::Ok);
        assert_eq!(ready.detail, "ready, d3-ultra on omlx");

        let default = ai_permissions_check(&AiPermissionsStatusDto {
            gateway: None,
            model: None,
            in_use: Some(AiModelInUseDto {
                gateway: "lab".into(),
                model: "d3-lab".into(),
                source: AiModelSource::Default,
            }),
            ..ai_permissions_status(AiPermissionsState::Ready)
        });
        assert_eq!(
            default.detail,
            "ready, d3-lab on lab, the default decision model"
        );

        let check = ai_permissions_check(&AiPermissionsStatusDto {
            unavailable_reason: Some("AI gateway omlx does not exist".into()),
            ..ai_permissions_status(AiPermissionsState::Unavailable)
        });
        assert_eq!(check.status, Status::Warn);
        assert_eq!(check.detail, "unavailable: AI gateway omlx does not exist");
    }
}
