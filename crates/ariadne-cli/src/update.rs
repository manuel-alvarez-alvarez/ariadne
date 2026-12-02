//! Explicit release checks and updates for a single installation.
mod local;

use std::process::{ExitCode, Output};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use ariadne_api::hosts::{BinarySource, HostDto, HostKind, SetupDto, SetupState, UpdateRequest};
use ariadne_client::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::cli::UpdateCommand;
use crate::commands::path_segment;
use crate::output::{Format, note, print};

const MANUAL: &str = "Upgrade on the target machine using its original installation method.";

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Manual,
    Unavailable,
    MissingAssets,
    UpToDate,
    Available,
    Installed,
}

#[derive(Serialize)]
struct Check {
    target: String,
    current: String,
    repository: Option<String>,
    platform: Option<String>,
    available: Option<String>,
    status: Status,
    can_install: bool,
    relaunch_desktop: bool,
    message: String,
}

struct Target {
    label: String,
    current: String,
    repository: Option<String>,
    platform: Option<String>,
    installable: bool,
    remote_prefix: Option<String>,
    desktop: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}

pub(crate) async fn run(
    command: UpdateCommand,
    host: Option<&str>,
    endpoint: Option<&str>,
    controller: &Client,
    format: Format,
) -> Result<ExitCode> {
    let local = matches!(host, None | Some("local")) && endpoint.is_none();
    let installation = if local {
        local::Installation::read()?
    } else {
        None
    };
    let named = host.filter(|host| *host != "local");
    let target = if local {
        local::target(installation.as_ref())
    } else {
        remote_target(controller, named).await?
    };
    let mut check = check(&target).await.map_err(|error| {
        anyhow::anyhow!(
            "Check failed for {} ({}): {error:#}",
            target.label,
            target.current
        )
    })?;
    if let UpdateCommand::Install { tag: expected } = command
        && check.status != Status::UpToDate
    {
        ensure!(check.can_install, "{}: {}", check.target, check.message);
        let tag = check.available.as_deref().context("missing release tag")?;
        if let Some(expected) = expected {
            ensure!(
                expected == tag,
                "The release changed to {tag}. Check again before installing."
            );
        }
        let repository = check
            .repository
            .as_deref()
            .context("missing release repository")?;
        progress(&format!(
            "Installing {tag} on {} (current {}).",
            check.target, check.current
        ));
        if let Some(installation) = &installation {
            installation
                .install(repository, tag, check.platform.as_deref().unwrap())
                .await?;
        } else {
            remote_install(controller, named.context(MANUAL)?, &target, repository, tag).await?;
        }
        check.current = tag.trim_start_matches('v').into();
        check.status = Status::Installed;
        check.can_install = false;
        check.relaunch_desktop = target.desktop;
        check.message = if target.desktop {
            "The daemon restarted and passed health checks. Quit and reopen Ariadne Desktop."
        } else {
            "The daemon restarted and passed health checks."
        }
        .into();
    }
    print(format, &check, || {
        outln!("Target: {}", check.target);
        outln!("Current: {}", check.current);
        if let Some(available) = &check.available {
            outln!("Latest stable release: {available}");
        }
        if let Some(repository) = &check.repository {
            outln!("Release repository: {repository}");
        }
        outln!("{}", check.message);
    })?;
    Ok(ExitCode::SUCCESS)
}

async fn remote_target(client: &Client, name: Option<&str>) -> Result<Target> {
    let (version, label, ssh) = if let Some(name) = name {
        ensure!(name != "all", "Select one named host.");
        let hosts: Vec<HostDto> = client.get_json("/v1/hosts").await?;
        let host = hosts
            .iter()
            .find(|host| host.name == name)
            .context("Unknown host")?;
        let name_encoded = path_segment(name);
        let version: ariadne_api::VersionResponse = client
            .get_json(&format!("/v1/hosts/{name_encoded}/version"))
            .await
            .map_err(|error| anyhow::anyhow!("Check failed for {name}: {}", error.human()))?;
        (version, name.to_owned(), host.kind == HostKind::Ssh)
    } else {
        let version = client.version().await.map_err(|error| {
            anyhow::anyhow!("Check failed for {}: {}", client.endpoint(), error.human())
        })?;
        (version, client.endpoint().to_owned(), false)
    };
    Ok(Target {
        label,
        current: version.version,
        repository: version.release_repository,
        installable: ssh
            && version.release_prefix.is_some()
            && version
                .release_target
                .as_deref()
                .is_some_and(supported_platform),
        platform: version.release_target,
        remote_prefix: version.release_prefix,
        desktop: false,
    })
}

async fn remote_install(
    client: &Client,
    name: &str,
    target: &Target,
    repository: &str,
    tag: &str,
) -> Result<()> {
    // The host name was resolved from the saved registry before checking.
    let encoded = path_segment(name);
    let path = format!("/v1/hosts/{encoded}/update");
    let request = UpdateRequest {
        source: Some(BinarySource::InstalledRelease {
            repository: repository.into(),
            tag: tag.into(),
            current: target.current.clone(),
            prefix: target.remote_prefix.as_deref().context(MANUAL)?.into(),
        }),
        tools: None,
    };
    let mut state: SetupDto = client.post_json(&path, &request).await?;
    let mut prior = String::new();
    loop {
        let progress_line = state
            .steps
            .iter()
            .find(|step| !step.complete)
            .map(|step| {
                step.error.as_ref().map_or_else(
                    || {
                        if step.title.is_empty() {
                            step.name.clone()
                        } else {
                            step.title.clone()
                        }
                    },
                    |error| format!("{}: {error}", step.name),
                )
            })
            .unwrap_or_default();
        if progress_line != prior {
            progress(&progress_line);
            prior = progress_line;
        }
        match state.state {
            SetupState::Complete => return Ok(()),
            SetupState::Failed | SetupState::Incomplete => {
                let failures = state
                    .steps
                    .iter()
                    .filter_map(|step| step.error.as_deref())
                    .collect::<Vec<_>>()
                    .join(". ");
                bail!(
                    "Update failed on {name}. {failures} Run ariadne host update-status {name} for recovery details."
                );
            }
            SetupState::Pending | SetupState::Running => {}
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        state = client.get_json(&path).await?;
    }
}

async fn check(target: &Target) -> Result<Check> {
    let mut result = Check {
        target: target.label.clone(),
        current: target.current.clone(),
        repository: target.repository.clone(),
        platform: target.platform.clone(),
        status: Status::Manual,
        available: None,
        can_install: false,
        relaunch_desktop: false,
        message: MANUAL.into(),
    };
    let Some(repository) = target.repository.as_deref() else {
        return Ok(result);
    };
    let Some(release) = latest(repository).await? else {
        result.status = Status::Unavailable;
        result.message = "No stable release is available.".into();
        return Ok(result);
    };
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .context("Release tag must begin with v")?,
    )?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Invalid stable release tag"
    );
    result.available = Some(release.tag_name);
    let current = Version::parse(&target.current)?;
    if version <= current {
        result.status = Status::UpToDate;
        result.message = if version == current {
            "This installation is up to date."
        } else {
            "This installation is newer than the latest stable release."
        }
        .into();
        return Ok(result);
    }
    if let Some(platform) = &target.platform {
        let assets = asset_names(platform, target.desktop);
        let missing: Vec<_> = assets
            .into_iter()
            .filter(|name| {
                !release
                    .assets
                    .iter()
                    .any(|asset| asset.name == *name && asset.state == "uploaded")
            })
            .collect();
        if !missing.is_empty() {
            result.status = Status::MissingAssets;
            result.message = format!("Missing release assets: {}.", missing.join(", "));
            return Ok(result);
        }
    }
    result.status = Status::Available;
    result.can_install = target.installable;
    result.message = if target.installable {
        "A newer release is available. Installation verifies its assets."
    } else {
        MANUAL
    }
    .into();
    Ok(result)
}

fn valid_repository(repository: &str) -> bool {
    repository.split_once('/').is_some_and(|(owner, name)| {
        [owner, name].into_iter().all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    })
}

fn supported_platform(platform: &str) -> bool {
    matches!(
        platform,
        "aarch64-apple-darwin"
            | "x86_64-apple-darwin"
            | "aarch64-unknown-linux-gnu"
            | "x86_64-unknown-linux-gnu"
    )
}

fn asset_names(platform: &str, desktop: bool) -> Vec<String> {
    let mut assets = vec![format!("ariadne-{platform}.tar.gz")];
    if desktop {
        let suffix = if platform.ends_with("-apple-darwin") {
            "app.tar.gz"
        } else {
            "tar.gz"
        };
        assets.push(format!("ariadne-desktop-{platform}.{suffix}"));
    }
    assets
}

async fn latest(repository: &str) -> Result<Option<Release>> {
    ensure!(valid_repository(repository), "Invalid release repository");
    let path = format!("repos/{repository}");
    let release = output(gh().args([
        "api",
        "--hostname",
        "github.com",
        &format!("{path}/releases/latest"),
    ]))
    .await?;
    if !release.status.success() && String::from_utf8_lossy(&release.stderr).contains("(HTTP 404)")
    {
        // GitHub also returns 404 for a repository the account cannot read.
        checked(gh().args(["api", "--hostname", "github.com", "--silent", &path])).await?;
        return Ok(None);
    }
    let response: Release = serde_json::from_slice(&success(release)?)?;
    ensure!(
        !response.prerelease && !response.draft,
        "GitHub returned an unpublished or prerelease version"
    );
    Ok(Some(response))
}

fn gh() -> Command {
    let mut command = Command::new("gh");
    command.env("GH_HOST", "github.com");
    command
}

async fn output(command: &mut Command) -> Result<Output> {
    command.kill_on_drop(true);
    let program = command
        .as_std()
        .get_program()
        .to_string_lossy()
        .into_owned();
    tokio::time::timeout(Duration::from_secs(300), command.output())
        .await
        .with_context(|| format!("{program} timed out"))?
        .with_context(|| format!("Cannot run {program}"))
}

fn success(output: Output) -> Result<Vec<u8>> {
    ensure!(
        output.status.success(),
        "{} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output.stdout)
}

async fn checked(command: &mut Command) -> Result<Vec<u8>> {
    success(output(command).await?)
}

fn progress(message: &str) {
    note(message);
}
