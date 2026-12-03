//! The fixed tool boundary of a watchdog session (042 rules 32 and 32a).
use std::path::{Path, PathBuf};

use ariadne_core::acp::LaunchConfig;
use ariadne_store::{SessionFilter, Store};
use serde_json::Value;

pub(crate) fn is_watchdog(config: &LaunchConfig) -> bool {
    config.mcp_servers.iter().any(|server| {
        server
            .env
            .iter()
            .any(|value| value.name == "ARIADNE_SEAT" && value.value == "watchdog")
    })
}

/// Resolve existing paths, including symbolic links, before checking their root.
fn under(path: &Path, roots: &[PathBuf]) -> bool {
    path.canonicalize()
        .is_ok_and(|path| roots.iter().any(|root| path.starts_with(root)))
}

pub(crate) async fn permits_read(store: &Store, cwd: &str, call: &Value) -> bool {
    if !matches!(call["kind"].as_str(), Some("read" | "search")) {
        return false;
    }
    let cwd = Path::new(cwd);
    let Some(home) = cwd.parent() else {
        return false;
    };
    let Ok(home) = home.canonicalize() else {
        return false;
    };
    let mut roots = vec![home];
    let Ok(repositories) = store.list_repositories().await else {
        return false;
    };
    for repository in repositories {
        if let Ok(path) = Path::new(&repository.path).canonicalize() {
            roots.push(path);
        }
    }
    let Ok(sessions) = store.list_sessions(SessionFilter::default()).await else {
        return false;
    };
    for session in sessions {
        if let Some(path) = session
            .worktree_path
            .and_then(|path| PathBuf::from(path).canonicalize().ok())
        {
            roots.push(path);
        }
    }
    let mut paths: Vec<&str> = call["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|location| location["path"].as_str())
        .collect();
    for input in ["rawInput", "input"] {
        for field in ["path", "file_path"] {
            if let Some(path) = call[input][field].as_str() {
                paths.push(path);
            }
        }
    }
    if paths.is_empty() {
        return under(cwd, &roots);
    }
    paths.into_iter().all(|path| {
        let path = Path::new(path);
        under(
            &if path.is_absolute() {
                path.to_path_buf()
            } else {
                cwd.join(path)
            },
            &roots,
        )
    })
}
