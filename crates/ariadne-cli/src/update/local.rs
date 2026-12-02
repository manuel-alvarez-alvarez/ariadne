use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use ariadne_api::hosts::MaintenanceDto;
use ariadne_client::{Client, endpoint};
use rustix::fs::{FlockOperation, flock};
use serde_json::json;
use tempfile::TempDir;
use tokio::process::Command;

use super::{MANUAL, Target, asset_names, checked, gh, progress};

pub(super) struct Installation {
    root: PathBuf,
    prefix: PathBuf,
    repository: Option<String>,
    desktop: Option<PathBuf>,
    worker_service: bool,
}

impl Installation {
    pub(super) fn read() -> Result<Option<Self>> {
        let root = endpoint::home(None).context("Cannot locate the Ariadne home")?;
        let file = match fs::read_to_string(root.join("install.env")) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Self::worker_install(root);
            }
            Err(error) => return Err(error).context("Cannot read the Ariadne install record"),
        };
        let mut entries = std::collections::BTreeMap::new();
        for line in file
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let (key, value) = line
                .split_once('=')
                .context("Invalid Ariadne install record")?;
            let value = value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(value);
            ensure!(
                !value
                    .chars()
                    .any(|c| matches!(c, '"' | '$' | '`') || c.is_control())
                    && entries.insert(key, value).is_none(),
                "Invalid Ariadne install record"
            );
        }
        let prefix = PathBuf::from(
            entries
                .get("ARIADNE_PREFIX")
                .context("Missing installed binary directory")?,
        );
        if !prefix.is_absolute()
            || prefix.join("ariadne").canonicalize().ok().as_ref()
                != Some(&std::env::current_exe()?.canonicalize()?)
        {
            return Ok(None);
        }
        let home = dirs::home_dir().context("Cannot locate the user home")?;
        let desktop = entries
            .get("ARIADNE_APP")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        if let Some(app) = &desktop {
            let valid = if cfg!(target_os = "macos") {
                [PathBuf::from("/Applications"), home.join("Applications")]
                    .iter()
                    .any(|dir| {
                        app == &dir.join("Ariadne.app") || app == &dir.join("Ariadne Desktop.app")
                    })
            } else {
                app == &prefix.join("ariadne-desktop")
            };
            ensure!(valid, "Unexpected Desktop install path. {MANUAL}");
        }
        let built_repository = option_env!("ARIADNE_RELEASE_REPOSITORY");
        let recorded_repository = entries.get("ARIADNE_RELEASE_REPOSITORY").copied();
        let repository = match (
            built_repository.filter(|repo| !repo.is_empty()),
            recorded_repository,
        ) {
            (Some(built), Some(recorded)) if built != recorded => None,
            (built, recorded) => recorded.or(built).map(str::to_owned),
        };
        Ok(Some(Self {
            root,
            prefix,
            repository,
            desktop: desktop.filter(|path| path.exists()),
            worker_service: false,
        }))
    }

    fn worker_install(root: PathBuf) -> Result<Option<Self>> {
        let Some(repository) =
            option_env!("ARIADNE_RELEASE_REPOSITORY").filter(|repo| !repo.is_empty())
        else {
            return Ok(None);
        };
        let home = dirs::home_dir().context("Cannot locate the user home")?;
        let prefix = home.join(".local/bin");
        let service = if cfg!(target_os = "macos") {
            home.join("Library/LaunchAgents/dev.ariadne.daemon.plist")
        } else {
            home.join(".config/systemd/user/ariadned.service")
        };
        if !service.is_file()
            || prefix.join("ariadne").canonicalize().ok().as_ref()
                != Some(&std::env::current_exe()?.canonicalize()?)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            root,
            prefix,
            repository: Some(repository.into()),
            desktop: None,
            worker_service: true,
        }))
    }

    pub(super) async fn install(&self, repository: &str, tag: &str, platform: &str) -> Result<()> {
        let _lock = self.lock()?;
        ensure!(
            Self::read()?.is_some_and(|now| now.repository.as_deref() == Some(repository)
                && now.prefix == self.prefix
                && now.desktop == self.desktop),
            "The installation changed. Check again before installing."
        );
        let client = Client::for_home(Some(self.root.clone()));
        let version = client
            .version()
            .await
            .context("Start the local daemon before updating")?;
        ensure!(
            version.version == env!("CARGO_PKG_VERSION")
                && version.release_repository.as_deref() == Some(repository)
                && version.release_prefix.as_deref().map(Path::new) == Some(self.prefix.as_path()),
            "The running daemon does not match this release installation. {MANUAL}"
        );
        let old_pid = client
            .health()
            .await?
            .pid
            .context("The daemon does not report its process ID")?;
        let maintenance: MaintenanceDto = client.get_json("/v1/maintenance").await.context(
            "The installed daemon does not support maintenance. Upgrade it manually first",
        )?;
        ensure!(
            !maintenance.active,
            "The daemon is already in maintenance. Finish or recover that operation first."
        );

        progress("Downloading and verifying the release assets.");
        let stage = tempfile::tempdir()?;
        let mut replacements = self.stage(stage.path(), repository, tag, platform).await?;
        progress("Waiting for the local daemon to finish active work.");
        let mut restarted = false;
        let install = async {
            let drain = async {
                loop {
                    let state = set_maintenance(&client, true).await?;
                    if state.ready {
                        return Ok::<(), anyhow::Error>(());
                    }
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            };
            tokio::select! {
                result = drain => result?,
                _ = tokio::signal::ctrl_c() => bail!("Cancelled while waiting for active work"),
            }
            progress("Replacing the installed programs.");
            for replacement in &mut replacements {
                replacement.apply()?;
            }
            progress("Restarting the local daemon and checking its health.");
            restarted = true;
            self.restart().await?;
            healthy(&client, tag.trim_start_matches('v'), Some(old_pid)).await
        }
        .await;

        if let Err(error) = install {
            if restarted {
                // The replacement daemon may have migrated the database, and
                // the previous daemon rejects a migrated database. Keep the
                // new files and leave admission closed.
                bail!(
                    "Update failed: {error:#}. The replacement daemon may have migrated the database, so the previous programs were not restored. Repair the daemon with the new release, check its health, then run ariadne daemon maintenance --active false."
                );
            }
            let changed = replacements.iter().any(|replacement| replacement.backed_up);
            let recovery = async {
                let failures: Vec<_> = replacements
                    .iter_mut()
                    .rev()
                    .filter_map(|replacement| replacement.restore().err())
                    .map(|error| format!("{error:#}"))
                    .collect();
                ensure!(failures.is_empty(), "{}", failures.join(". "));
                if changed {
                    self.restart().await?;
                }
                healthy(&client, &version.version, None).await?;
                set_maintenance(&client, false).await?;
                Ok::<_, anyhow::Error>(())
            }
            .await;
            if let Err(recovery) = recovery {
                bail!(
                    "Update failed: {error:#}. Recovery failed: {recovery:#}. Repair and start the daemon, check its health, then run ariadne daemon maintenance --active false."
                );
            }
            bail!(
                "Update failed: {error:#}. The previous installation is healthy and scheduling resumed. Check the error before retrying."
            );
        }

        set_maintenance(&client, false).await.context(
            "The replacement daemon is healthy, but admission remains closed. Run ariadne daemon maintenance --active false",
        )?;
        Ok(())
    }

    fn lock(&self) -> Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join("release-update.lock"))?;
        flock(&file, FlockOperation::NonBlockingLockExclusive)
            .context("Another local release installation is in progress")?;
        Ok(file)
    }

    async fn restart(&self) -> Result<()> {
        if self.worker_service {
            use crate::commands::daemon::service::{LAUNCHD_LABEL, SYSTEMD_UNIT};

            if cfg!(target_os = "linux") {
                checked(Command::new("systemctl").args(["--user", "restart", SYSTEMD_UNIT]))
                    .await?;
            } else {
                let uid = rustix::process::getuid().as_raw();
                let gui = format!("gui/{uid}/{LAUNCHD_LABEL}");
                let service = if checked(Command::new("launchctl").args(["print", &gui]))
                    .await
                    .is_ok()
                {
                    gui
                } else {
                    format!("user/{uid}/{LAUNCHD_LABEL}")
                };
                checked(Command::new("launchctl").args(["kickstart", "-k", &service])).await?;
            }
            return Ok::<(), anyhow::Error>(());
        }
        checked(
            Command::new(self.prefix.join("ariadne"))
                .args(["daemon", "--home"])
                .arg(&self.root)
                .args(["restart", "--timeout", "30"])
                .env_remove("ARIADNE_ENDPOINT")
                .env_remove("ARIADNE_SOCKET"),
        )
        .await?;
        Ok(())
    }

    async fn stage(
        &self,
        stage: &Path,
        repository: &str,
        tag: &str,
        platform: &str,
    ) -> Result<Vec<Replacement>> {
        let output = checked(gh().arg("--version")).await?;
        let version = std::str::from_utf8(&output)?
            .split_whitespace()
            .nth(2)
            .context("Cannot read the GitHub CLI version")?;
        ensure!(
            semver::Version::parse(version)? >= semver::Version::new(2, 102, 0),
            "Install GitHub CLI 2.102.0 or later to verify releases"
        );
        let assets = asset_names(platform, self.desktop.is_some());
        for asset in &assets {
            checked(
                gh().args([
                    "release",
                    "download",
                    tag,
                    "--repo",
                    repository,
                    "--pattern",
                    asset,
                    "--dir",
                ])
                .arg(stage),
            )
            .await?;
            checked(
                gh().args(["attestation", "verify"])
                    .arg(stage.join(asset))
                    .args([
                        "--repo",
                        repository,
                        "--signer-workflow",
                        &format!("{repository}/.github/workflows/release.yml"),
                        "--source-ref",
                        &format!("refs/tags/{tag}"),
                    ]),
            )
            .await
            .with_context(|| {
                format!("Verification failed for {asset}. Installed files were preserved")
            })?;
        }

        unpack(stage, &assets[0], false, &["ariadne", "ariadned"]).await?;
        let mut replacements = vec![
            Replacement::prepare(&stage.join("ariadne"), self.prefix.join("ariadne"), false)
                .await?,
            Replacement::prepare(&stage.join("ariadned"), self.prefix.join("ariadned"), false)
                .await?,
        ];
        checked(Command::new(replacements[0].staged_path()).args([
            "daemon",
            "maintenance",
            "--help",
        ]))
        .await
        .context("The replacement CLI lacks maintenance support")?;
        let protocol =
            checked(Command::new(replacements[1].staged_path()).arg("--maintenance-protocol"))
                .await?;
        ensure!(
            protocol == b"1\n",
            "The replacement daemon lacks maintenance protocol 1"
        );
        if let Some(app) = &self.desktop {
            let mac = cfg!(target_os = "macos");
            let name = if mac {
                "Ariadne Desktop.app"
            } else {
                "ariadne-desktop"
            };
            unpack(stage, &assets[1], mac, &[name]).await?;
            let replacement = Replacement::prepare(&stage.join(name), app.clone(), mac).await?;
            if mac {
                // A verified bundle can still carry the quarantine bit from its archive.
                let _ = checked(
                    Command::new("xattr")
                        .args(["-r", "-d", "com.apple.quarantine"])
                        .arg(replacement.staged_path()),
                )
                .await;
            }
            replacements.push(replacement);
        }
        Ok(replacements)
    }
}

pub(super) fn target(installation: Option<&Installation>) -> Target {
    let repository = match installation {
        Some(installation) => installation.repository.clone(),
        None => option_env!("ARIADNE_RELEASE_REPOSITORY").map(str::to_owned),
    };
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", arch @ ("aarch64" | "x86_64")) => Some(format!("{arch}-apple-darwin")),
        ("linux", arch @ ("aarch64" | "x86_64")) => Some(format!("{arch}-unknown-linux-gnu")),
        _ => None,
    };
    let installable = installation.is_some() && repository.is_some() && platform.is_some();
    Target {
        label: "local".into(),
        current: env!("CARGO_PKG_VERSION").into(),
        repository,
        platform,
        installable,
        remote_prefix: None,
        desktop: installation.is_some_and(|installation| installation.desktop.is_some()),
    }
}

async fn set_maintenance(client: &Client, active: bool) -> Result<MaintenanceDto> {
    let state: MaintenanceDto = client
        .post_json("/v1/maintenance", &json!({ "active": active }))
        .await?;
    ensure!(
        state.active == active,
        "The daemon did not confirm the requested maintenance state"
    );
    Ok(state)
}

async fn healthy(client: &Client, version: &str, previous_pid: Option<u32>) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(health) = client.health().await
                && health.status == "ok"
                && health.pid.is_some()
                && health.pid != previous_pid
                && client
                    .version()
                    .await
                    .is_ok_and(|reported| reported.version == version)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .with_context(|| {
        format!("The daemon did not report the expected process and version {version}")
    })
}

async fn unpack(stage: &Path, asset: &str, mac: bool, files: &[&str]) -> Result<()> {
    let mut command = Command::new("tar");
    if mac {
        command.arg("--mac-metadata");
    }
    checked(
        command
            .arg("-xzf")
            .arg(stage.join(asset))
            .arg("-C")
            .arg(stage)
            .args(files),
    )
    .await?;
    Ok(())
}

struct Replacement {
    staging: Option<TempDir>,
    destination: PathBuf,
    backed_up: bool,
}

impl Replacement {
    async fn prepare(source: &Path, destination: PathBuf, bundle: bool) -> Result<Self> {
        let metadata = destination.symlink_metadata()?;
        ensure!(
            if bundle {
                metadata.is_dir()
            } else {
                metadata.is_file()
            },
            "Unexpected installation path {}. {MANUAL}",
            destination.display()
        );
        let source_metadata = source.symlink_metadata()?;
        ensure!(
            if bundle {
                source_metadata.is_dir()
            } else {
                source_metadata.is_file()
            },
            "The verified archive has an invalid asset at {}",
            source.display()
        );
        let staging = tempfile::Builder::new()
            .prefix(".ariadne-update-")
            .tempdir_in(
                destination
                    .parent()
                    .context("Missing installation directory")?,
            )?;
        let replacement = Self {
            staging: Some(staging),
            destination,
            backed_up: false,
        };
        if bundle {
            checked(
                Command::new("ditto")
                    .arg(source)
                    .arg(replacement.staged_path()),
            )
            .await?;
        } else {
            fs::copy(source, replacement.staged_path())?;
            fs::set_permissions(replacement.staged_path(), metadata.permissions())?;
        }
        Ok(replacement)
    }

    fn directory(&self) -> &Path {
        self.staging.as_ref().unwrap().path()
    }

    fn staged_path(&self) -> PathBuf {
        self.directory().join("replacement")
    }

    fn backup(&self) -> PathBuf {
        self.directory().join("previous")
    }

    fn apply(&mut self) -> Result<()> {
        // Keep the original file until the atomic rename. Bundles are directories
        // and must move out of the way first.
        if self.destination.is_dir() {
            fs::rename(&self.destination, self.backup())?;
        } else {
            fs::hard_link(&self.destination, self.backup())?;
        }
        self.backed_up = true;
        fs::rename(self.staged_path(), &self.destination)?;
        Ok(())
    }

    fn restore(&mut self) -> Result<()> {
        if self.backed_up {
            let restore = (|| {
                if self.destination.is_dir() {
                    fs::rename(&self.destination, self.staged_path())?;
                }
                fs::rename(self.backup(), &self.destination)
            })();
            if let Err(error) = restore {
                let path = self.staging.take().unwrap().keep();
                return Err(error).with_context(|| {
                    format!("Restore the original files from {}", path.display())
                });
            }
            self.backed_up = false;
        }
        Ok(())
    }
}
