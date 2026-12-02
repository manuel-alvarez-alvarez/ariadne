use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;
use tauri::ipc::Channel;

/// Use the CLI recorded by this machine's installer, including custom prefixes.
fn installed_cli() -> Result<PathBuf, String> {
    let home = std::env::var_os("ARIADNE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".ariadne")))
        .ok_or("Cannot find the Ariadne home.")?;
    let record = std::fs::read_to_string(home.join("install.env")).map_err(|_| {
        "No readable installation record. Upgrade Ariadne with its original installation method."
    })?;
    let mut prefixes = record
        .lines()
        .filter_map(|line| line.strip_prefix("ARIADNE_PREFIX="));
    let prefix = prefixes
        .next()
        .ok_or("The installation record has no binary directory.")?;
    let prefix = prefix
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(prefix);
    let path = PathBuf::from(prefix);
    if prefixes.next().is_some()
        || !path.is_absolute()
        || prefix
            .chars()
            .any(|c| matches!(c, '"' | '$' | '`') || c.is_control())
    {
        return Err("The installation record has an invalid binary directory.".into());
    }
    Ok(path.join("ariadne"))
}

#[tauri::command]
pub(crate) async fn release_update(
    endpoint: Option<String>,
    host: Option<String>,
    tag: Option<String>,
    progress: Channel<String>,
) -> Result<Value, String> {
    if endpoint.as_ref().is_some_and(|url| {
        !tauri::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    }) {
        return Err("Select an HTTP or HTTPS daemon address.".into());
    }
    if host.as_ref().is_some_and(|name| {
        name.is_empty()
            || matches!(name.as_str(), "local" | "all")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    }) || (host.is_some() && endpoint.is_none())
    {
        return Err("Select one named host from the connected daemon.".into());
    }
    if tag.is_some() && endpoint.is_some() && host.is_none() {
        return Err("Upgrade this daemon on its machine or select its saved SSH host.".into());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let cli = installed_cli()?;
        let mut command = Command::new(&cli);
        // Finder and other desktop launchers may omit common GitHub CLI locations.
        let mut paths: Vec<PathBuf> =
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_else(OsString::new))
                .collect();
        if let Some(prefix) = cli.parent() {
            paths.push(prefix.to_path_buf());
        }
        paths
            .extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
        if let Ok(path) = std::env::join_paths(paths) {
            command.env("PATH", path);
        }
        command.args(["--format", "json"]);
        if let Some(endpoint) = endpoint {
            command.arg(format!("--endpoint={endpoint}"));
        }
        if let Some(host) = host {
            command.arg(format!("--host={host}"));
        }
        command.arg("update");
        if let Some(tag) = tag {
            command.arg("install").arg(format!("--tag={tag}"));
        } else {
            command.arg("check");
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Cannot run {}. {error}", cli.display()))?;
        let mut last_message = String::new();
        let stderr = child.stderr.take().expect("piped stderr");
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(message) = serde_json::from_str::<Value>(&line)
                .ok()
                .and_then(|error| error["error"]["message"].as_str().map(str::to_owned))
            {
                last_message = message;
            } else {
                last_message = line;
                let _ = progress.send(last_message.clone());
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(if last_message.is_empty() {
                format!("Update command failed ({})", output.status)
            } else {
                last_message
            });
        }
        serde_json::from_slice(&output.stdout).map_err(|_| {
            "The installed CLI could not report release updates. Upgrade it with the installer."
                .into()
        })
    })
    .await
    .map_err(|error| error.to_string())?
}
