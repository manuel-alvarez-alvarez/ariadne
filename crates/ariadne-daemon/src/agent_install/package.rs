//! The install of an agent that is an npm or a Python package, with the
//! runner on the daemon's `PATH`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use ariadne_core::probe::which;

use super::Failure;

/// How a runner is started, whichever it is.
pub(super) struct Runner<'a> {
    /// The agent the package belongs to.
    pub(super) id: &'a str,
    /// The daemon's `PATH`.
    pub(super) path: &'a OsStr,
    pub(super) limit: Duration,
    pub(super) stop: &'a CancellationToken,
}

/// Why `path` cannot install an npm package for the agent `id`, where it
/// cannot.
pub(super) fn without_npm(id: &str, path: &OsStr) -> Option<String> {
    (which(path, "npm").is_none() || which(path, "node").is_none())
        .then(|| format!("{id} needs Node.js and npm, and this machine does not have them"))
}

/// Why `path` cannot install a Python package for the agent `id`, where it
/// cannot.
pub(super) fn without_uv(id: &str, path: &OsStr) -> Option<String> {
    which(path, "uv")
        .is_none()
        .then(|| format!("{id} needs uv, and this machine does not have it"))
}

/// Install the npm package `package` into the new directory `out`: the path
/// of its program, relative to `out`.
pub(super) async fn npm(
    runner: &Runner<'_>,
    package: &str,
    out: &Path,
) -> Result<PathBuf, Failure> {
    let pin = Pin::npm(package).ok_or_else(|| inexact(package))?;
    let npm = match without_npm(runner.id, runner.path) {
        Some(cause) => return Err(Failure::Failed(cause)),
        None => which(runner.path, "npm").unwrap_or_else(|| "npm".into()),
    };
    std::fs::create_dir(out)?;
    // npm 12 runs an install script only where `allowScripts` names its
    // package, and some agents get their program from one. It names the
    // agent's own package at this version, so no dependency gets the same.
    let spec = format!("{}@{}", pin.name, pin.version);
    let manifest = json!({"private": true, "allowScripts": {spec.as_str(): true}});
    std::fs::write(out.join("package.json"), manifest.to_string())?;
    let mut command = Command::new(npm);
    command
        .args(["install", "--no-audit", "--no-fund", "--global=false"])
        .arg("--prefix")
        .arg(out)
        .arg("--")
        .arg(&spec);
    runner.run("npm", command, out).await?;

    let modules = Path::new("node_modules");
    let manifest = std::fs::read(out.join(modules).join(&pin.name).join("package.json"))?;
    let manifest: Value = serde_json::from_slice(&manifest)
        .map_err(|error| Failure::Failed(format!("reading the package of {package}: {error}")))?;
    let names: Vec<String> = match manifest.get("bin") {
        // One path is the program with the name of the package.
        Some(Value::String(_)) => vec![pin.unscoped().to_string()],
        Some(Value::Object(programs)) => programs.keys().cloned().collect(),
        _ => Vec::new(),
    };
    program(package, pin.unscoped(), &names, out, &modules.join(".bin"))
}

/// Install the Python package `package` into the new directory `out`: the
/// path of its program, relative to `out`.
pub(super) async fn uv(runner: &Runner<'_>, package: &str, out: &Path) -> Result<PathBuf, Failure> {
    let pin = Pin::python(package).ok_or_else(|| inexact(package))?;
    let uv = match without_uv(runner.id, runner.path) {
        Some(cause) => return Err(Failure::Failed(cause)),
        None => which(runner.path, "uv").unwrap_or_else(|| "uv".into()),
    };
    // The directory gets another name later, so its scripts must find their
    // interpreter from their own place.
    let mut command = Command::new(&uv);
    command
        .args(["venv", "--no-project", "--relocatable"])
        .arg(out);
    let parent = out.parent().unwrap_or(out);
    runner.run("uv", command, parent).await?;
    let mut command = Command::new(&uv);
    command
        .args(["pip", "install", "--python"])
        .arg(out.join("bin/python"))
        .arg("--")
        .arg(format!("{}=={}", pin.name, pin.version));
    runner.run("uv", command, parent).await?;

    let names = console_scripts(out, &pin.name)?;
    program(package, &pin.name, &names, out, Path::new("bin"))
}

/// The one program of a package, out of the `names` it declares, in the
/// directory `bin` of `out`.
fn program(
    package: &str,
    own: &str,
    names: &[String],
    out: &Path,
    bin: &Path,
) -> Result<PathBuf, Failure> {
    let missing = || Failure::Failed(format!("{package} has no program to start"));
    let name = match names {
        [only] => only,
        many => many.iter().find(|name| *name == own).ok_or_else(missing)?,
    };
    // npm links a program under the last part of its name.
    let name = name.rsplit('/').next().unwrap_or(name);
    if matches!(name, "" | "." | "..") {
        return Err(missing());
    }
    let path = bin.join(name);
    match out.join(&path).is_file() {
        true => Ok(path),
        false => Err(missing()),
    }
}

/// The console scripts that the installed package `name` declares.
fn console_scripts(out: &Path, name: &str) -> Result<Vec<String>, Failure> {
    let wanted = normalized(name);
    for python in std::fs::read_dir(out.join("lib"))? {
        let Ok(packages) = std::fs::read_dir(python?.path().join("site-packages")) else {
            continue;
        };
        for package in packages {
            let package = package?;
            let file = package.file_name();
            let Some((found, _)) = file
                .to_str()
                .and_then(|file| file.strip_suffix(".dist-info"))
                .and_then(|file| file.rsplit_once('-'))
            else {
                continue;
            };
            if normalized(found) == wanted {
                let entries = std::fs::read_to_string(package.path().join("entry_points.txt"));
                return Ok(scripts(&entries.unwrap_or_default()));
            }
        }
    }
    Ok(Vec::new())
}

/// The names in the `[console_scripts]` section of an `entry_points.txt`.
fn scripts(entries: &str) -> Vec<String> {
    let mut section = "";
    let mut names = Vec::new();
    for line in entries.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']').trim();
        } else if section == "console_scripts"
            && !line.starts_with(['#', ';'])
            && let Some((name, _)) = line.split_once('=')
        {
            names.push(name.trim().to_string());
        }
    }
    names
}

/// A Python package name as the package index compares it.
fn normalized(name: &str) -> String {
    name.to_ascii_lowercase().replace(['_', '.'], "-")
}

fn inexact(package: &str) -> Failure {
    Failure::Failed(format!("{package} names no exact version"))
}

/// A package at one exact version.
struct Pin {
    name: String,
    version: String,
}

impl Pin {
    /// `name@1.2.3` or `@scope/name@1.2.3`. A name of another form is a URL,
    /// a path or a flag to npm, so it is no pin.
    fn npm(package: &str) -> Option<Self> {
        let (name, version) = package.rsplit_once('@')?;
        let (scope, bare) = match name.strip_prefix('@') {
            Some(scoped) => {
                let (scope, bare) = scoped.split_once('/')?;
                (Some(scope), bare)
            }
            None => (None, name),
        };
        (scope.is_none_or(is_name) && is_name(bare)).then_some(())?;
        Self::of(name, version)
    }

    /// `name==1.2.3`, or `name@1.2.3` as `uvx` also takes it.
    fn python(package: &str) -> Option<Self> {
        let (name, version) = package
            .split_once("==")
            .or_else(|| package.split_once('@'))?;
        is_name(name).then_some(())?;
        Self::of(name, version)
    }

    /// Three numbers, and behind them only what a pre-release or a build
    /// adds. Fewer numbers, `x` and `*` are ranges.
    fn of(name: &str, version: &str) -> Option<Self> {
        let end = version
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(version.len());
        let (numbers, rest) = version.split_at(end);
        let numbers = numbers.trim_end_matches('.');
        let parts: Vec<&str> = numbers.split('.').collect();
        let exact = parts.len() >= 3
            && parts.iter().all(|part| !part.is_empty())
            && !rest.starts_with(['x', 'X'])
            && rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-+.".contains(c));
        exact.then(|| Self {
            name: name.to_string(),
            version: version.to_string(),
        })
    }

    fn unscoped(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }
}

/// Whether `name` is one plain word of a package name.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Ends the process group of a runner, however its install ends.
struct Group(Option<Pid>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

impl Runner<'_> {
    /// Run one command of `name` in `cwd` to its end. A failure is the last
    /// line of its stderr that is not empty.
    async fn run(&self, name: &str, mut command: Command, cwd: &Path) -> Result<(), Failure> {
        let mut child = command
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| Failure::Failed(format!("starting {name}: {error}")))?;
        let group = Group(child.id().and_then(|pid| Pid::from_raw(pid as i32)));
        let stderr = child.stderr.take();
        let ended = async {
            let mut last = None;
            if let Some(stderr) = stderr {
                let mut lines = BufReader::new(stderr).split(b'\n');
                while let Some(line) = lines.next_segment().await? {
                    let line = String::from_utf8_lossy(&line).trim().to_string();
                    if !line.is_empty() {
                        last = Some(line);
                    }
                }
            }
            Ok::<_, Failure>((child.wait().await?, last))
        };
        let (status, last) = tokio::select! {
            biased;
            () = self.stop.cancelled() => return Err(Failure::Stopped),
            ended = tokio::time::timeout(self.limit, ended) => match ended {
                Ok(ended) => ended?,
                Err(_) => return Err(Failure::Failed(format!("{name} ran out of time"))),
            },
        };
        drop(group);
        match status.success() {
            true => Ok(()),
            false => Err(Failure::Failed(
                last.unwrap_or_else(|| format!("{name} ended with {status}")),
            )),
        }
    }
}
