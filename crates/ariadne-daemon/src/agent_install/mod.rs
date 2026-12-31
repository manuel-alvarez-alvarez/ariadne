//! The install of a registry agent under the home of Ariadne (agent-install).
//!
//! An install works in a temporary directory beside the version directory,
//! and gives it that name only when every check passed. So a version
//! directory is always complete.
//!
//! [`Installer`] makes the files of one version. The operations of the user
//! — install, upgrade, uninstall — are in `operations`. What a source commands
//! on this host is in `set`.

mod archive;
mod download;
mod operations;
mod package;
mod set;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use tokio_util::sync::CancellationToken;

use ariadne_api::agents::AgentOperationPhase;
use ariadne_store::InstalledAgent;

use crate::acp_index::{Distribution, IndexAgent, refuse_shell};
use crate::timeouts::Timeouts;

pub use crate::acp_index::{is_musl, platform_key};
pub use download::{ArchiveFetch, ArchiveResponse};
pub(crate) use operations::{Operations, Refusal};
pub(crate) use set::{Refused, SyncedSet, set_of};

/// The first part of the name of a temporary directory.
const TEMPORARY: &str = ".tmp-";

/// Why an install did not end with an installed agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The daemon stops. Nobody is told a cause.
    Stopped,
    /// The cause, as the user reads it.
    Failed(String),
}

impl Failure {
    fn failed(cause: &str) -> Self {
        Self::Failed(cause.to_string())
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// Who hears how far an install is.
pub(crate) trait Reporter: Send + Sync {
    fn phase(&self, phase: AgentOperationPhase) -> BoxFuture<'_, ()>;
    fn received(&self, received: u64, total: Option<u64>) -> BoxFuture<'_, ()>;
}

/// The size limits of an archive. A test sets smaller ones.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ArchiveLimits {
    /// The bytes of the download.
    pub download: u64,
    /// The bytes of the extracted files in total, and of a tar archive once
    /// it is decompressed.
    pub extracted: u64,
    /// The bytes that the names and the headers may take in memory.
    pub metadata: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            download: 500 * 1024 * 1024,
            extracted: 2 * 1024 * 1024 * 1024,
            metadata: 16 * 1024 * 1024,
        }
    }
}

/// Makes the files of one agent version on this machine.
#[derive(Clone)]
pub(crate) struct Installer {
    /// `<ariadne home>/agents`.
    pub(crate) root: Arc<PathBuf>,
    /// This machine's platform key in the index.
    pub(crate) platform: Arc<str>,
    /// The daemon's `PATH`, which holds the package runners.
    pub(crate) path: Arc<OsString>,
    pub(crate) fetch: Arc<dyn ArchiveFetch>,
    pub(crate) limits: ArchiveLimits,
    pub(crate) timeouts: Timeouts,
}

/// The complete files of one version, still under their temporary name.
/// Dropped, they are removed.
pub(crate) struct Staged {
    temporary: tempfile::TempDir,
    out: PathBuf,
    to: PathBuf,
    pub(crate) record: InstalledAgent,
}

impl Installer {
    pub(crate) fn new(home: &Path, path: OsString) -> Self {
        Self {
            root: Arc::new(home.join("agents")),
            platform: crate::acp_index::this_platform().into(),
            path: Arc::new(path),
            fetch: Arc::new(download::HttpsArchives),
            limits: ArchiveLimits::default(),
            timeouts: Timeouts::default(),
        }
    }

    pub(crate) fn agent_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub(crate) fn version_dir(&self, id: &str, version: &str) -> PathBuf {
        self.agent_dir(id).join(version)
    }

    /// The program that a record starts.
    pub(crate) fn program(&self, record: &InstalledAgent) -> PathBuf {
        self.version_dir(&record.id, &record.version)
            .join(&record.program)
    }

    /// Why this machine cannot install `agent` before it
    /// asks for a file: the agent has no kind here, or its package runner is missing.
    pub(crate) fn blocked(&self, agent: &IndexAgent) -> Option<String> {
        match agent.distribution(&self.platform) {
            None => Some(self.no_build(&agent.id)),
            Some(Distribution::Binary(_)) => None,
            Some(Distribution::Npx(_)) => package::without_npm(&agent.id, &self.path),
            Some(Distribution::Uvx(_)) => package::without_uv(&agent.id, &self.path),
        }
    }

    fn no_build(&self, id: &str) -> String {
        format!("{id} has no build for {}", self.platform)
    }

    /// Install `agent` for this machine, up to the rename.
    pub(crate) async fn install(
        &self,
        agent: &IndexAgent,
        stop: &CancellationToken,
        reporter: &dyn Reporter,
    ) -> Result<Staged, Failure> {
        let distribution = agent
            .distribution(&self.platform)
            .ok_or_else(|| Failure::Failed(self.no_build(&agent.id)))?;
        let dir = self.agent_dir(&agent.id);
        std::fs::create_dir_all(&dir)?;
        let temporary = tempfile::Builder::new()
            .prefix(TEMPORARY)
            .tempdir_in(&dir)?;
        let out = temporary.path().join("out");
        let runner = package::Runner {
            id: &agent.id,
            path: &self.path,
            limit: self.timeouts.agent_package_install,
            stop,
        };
        let program = match &distribution {
            Distribution::Binary(target) => {
                let archive = temporary.path().join("download");
                reporter.phase(AgentOperationPhase::Downloading).await;
                let sum = download::download(
                    self.fetch.as_ref(),
                    &target.archive,
                    &archive,
                    self.limits.download,
                    self.timeouts.agent_download_stall,
                    stop,
                    reporter,
                )
                .await?;
                if let Some(wanted) = &target.sha256
                    && !sum.eq_ignore_ascii_case(wanted)
                {
                    return Err(Failure::Failed(format!(
                        "Checksum mismatch for {}",
                        agent.id
                    )));
                }
                reporter.phase(AgentOperationPhase::Installing).await;
                let format = archive::Format::of(&target.archive);
                let (to, cmd) = (out.clone(), target.cmd.clone());
                let (limits, stop) = (self.limits, stop.clone());
                // Waited for even when the daemon stops: it reads `stop`
                // itself, so nothing writes while the directory goes.
                tokio::task::spawn_blocking(move || {
                    archive::extract(&archive, format, &to, &cmd, limits, &stop)
                })
                .await
                .map_err(|error| Failure::Failed(format!("extracting the archive: {error}")))??
            }
            Distribution::Npx(package) => {
                reporter.phase(AgentOperationPhase::Installing).await;
                package::npm(&runner, &package.package, &out).await?
            }
            Distribution::Uvx(package) => {
                reporter.phase(AgentOperationPhase::Installing).await;
                package::uv(&runner, &package.package, &out).await?
            }
        };
        let program = program
            .to_str()
            .ok_or_else(|| Failure::failed("unsafe cmd"))?
            .to_string();
        // A package names its program only once it is here.
        refuse_shell(&program, distribution.args())
            .map_err(|reason| Failure::Failed(format!("the program of {} {reason}", agent.id)))?;
        let json = |value: serde_json::Result<String>| {
            value.map_err(|error| Failure::Failed(error.to_string()))
        };
        Ok(Staged {
            temporary,
            out,
            to: self.version_dir(&agent.id, &agent.version),
            record: InstalledAgent {
                id: agent.id.clone(),
                version: agent.version.clone(),
                kind: distribution.kind().as_str().to_string(),
                entry: agent.entry.to_string(),
                program,
                args: json(serde_json::to_string(distribution.args()))?,
                env: json(serde_json::to_string(distribution.env()))?,
                installed_at: String::new(),
            },
        })
    }
}

impl Staged {
    /// Give the files the name of their version. Files that already have it
    /// are an incomplete copy, and they go.
    pub(crate) fn place(self) -> Result<InstalledAgent, Failure> {
        if self.to.symlink_metadata().is_ok() {
            std::fs::rename(&self.to, self.temporary.path().join("replaced"))?;
        }
        std::fs::rename(&self.out, &self.to)?;
        Ok(self.record)
    }
}
