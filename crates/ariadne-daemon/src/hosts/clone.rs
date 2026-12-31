//! The clone of a repository from its Git remote onto a host: the clone that
//! host setup runs over SSH (hosts, "Content of a setup clone"), and the clone
//! a host runs for the sync of a repository it has no checkout of (hosts,
//! "Content of a setup clone", "Clone of a missing repository").
//!
//! Both clone from the Git remote, so the checkout takes the remote's history
//! and no local edit or untracked file. Both copy the `known_hosts` lines that
//! this machine trusts for the Git host, so the host trusts the same key.

use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use ariadne_api::repositories::CloneRepositoryRequest;

use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;
use url::Url;

/// The SSH server of a Git remote URL, as `ssh` names it.
#[derive(Debug, PartialEq)]
pub(super) struct SshHost {
    pub(super) user: Option<String>,
    pub(super) host: String,
    pub(super) port: Option<u16>,
}

impl SshHost {
    /// The name a `known_hosts` lookup uses: `host`, or `[host]:port` off port 22.
    pub(super) fn lookup(&self) -> String {
        match self.port {
            Some(port) if port != 22 => format!("[{}]:{port}", self.host),
            _ => self.host.clone(),
        }
    }

    /// The `ssh` destination that checks the host key by hand.
    fn destination(&self) -> String {
        let at = self
            .user
            .as_ref()
            .map(|u| format!("{u}@"))
            .unwrap_or_default();
        match self.port {
            Some(port) if port != 22 => format!("{at}{} -p {port}", self.host),
            _ => format!("{at}{}", self.host),
        }
    }
}

/// The SSH server of `url`, for an `ssh://` URL or an scp-like `[user@]host:path`.
/// None for any other remote, or a host name `ssh` would not take as written.
pub(super) fn ssh_host(url: &str) -> Option<SshHost> {
    let (user, host, port) = if let Some(rest) = ["ssh://", "git+ssh://", "ssh+git://"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme))
    {
        let parsed = Url::parse(&format!("ssh://{rest}")).ok()?;
        let user = (!parsed.username().is_empty()).then(|| parsed.username().to_owned());
        (user, parsed.host_str()?.to_owned(), parsed.port())
    } else if url.contains("://") {
        return None;
    } else {
        let (authority, _) = url.split_once(':')?;
        if authority.contains('/') {
            return None;
        }
        match authority.rsplit_once('@') {
            Some((user, host)) => (Some(user.to_owned()), host.to_owned(), None),
            None => (None, authority.to_owned(), None),
        }
    };
    let plain = |s: &str| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    (plain(&host) && user.as_deref().is_none_or(plain)).then_some(SshHost { user, host, port })
}

/// The host a remote URL names, for an error message; never its credentials or path.
fn remote_host(url: &str, ssh: Option<&SshHost>) -> String {
    ssh.map(|h| h.host.clone())
        .or_else(|| Url::parse(url).ok()?.host_str().map(str::to_owned))
        .unwrap_or_else(|| "the Git remote".to_owned())
}

/// What a failed clone on the worker means, from the one word its script printed.
pub(super) fn clone_failure(
    outcome: &str,
    destination: &str,
    branch: &str,
    ssh: Option<&SshHost>,
    url: &str,
) -> String {
    let host = remote_host(url, ssh);
    match outcome {
        "destination" => format!(
            "clone failed: the destination {destination} already exists on the worker, and setup never overwrites a directory; choose another destination or remove it, then retry"
        ),
        "git" => {
            "clone failed: Git is not on the worker's PATH; install Git on the worker, then retry"
                .into()
        }
        "host-key" => match ssh {
            Some(ssh) => format!(
                "clone failed: the worker does not trust the SSH host key of {host}, check the worker's SSH known-hosts configuration; on the worker, run `ssh -T {}` once and check the fingerprint, then retry",
                ssh.destination()
            ),
            None => format!("clone failed: the worker does not trust the SSH host key of {host}"),
        },
        "authentication" => format!(
            "clone failed: worker Git authentication to {host} was refused; add the worker's SSH key to your account on {host}, or sign in to {host} on the worker, then retry"
        ),
        "branch" => format!("clone failed: the Git remote on {host} has no branch {branch}"),
        _ => format!(
            "clone failed: the worker's Git could not clone from {host}; check that the worker can reach it, then retry"
        ),
    }
}

/// Quote `value` for `sh`.
pub(super) fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The `sh` lines that add `known` to `$HOME/.ssh/known_hosts` unless that
/// file already knows `lookup`. Appending keeps every entry, also a last line
/// with no newline.
pub(super) fn trust_lines(known: &str, lookup: &str) -> String {
    format!(
        r#"known={known}
if [ -n "$known" ]; then
    [ -d "$HOME/.ssh" ] || mkdir -m 700 -- "$HOME/.ssh"
    if ! ssh-keygen -F {lookup} -f "$HOME/.ssh/known_hosts" >/dev/null 2>&1; then
        f="$HOME/.ssh/known_hosts"
        [ ! -s "$f" ] || [ -z "$(tail -c 1 "$f")" ] || printf '\n' >> "$f"
        printf '%s\n' "$known" >> "$f"
    fi
fi
"#,
        known = quote(known),
        lookup = quote(lookup),
    )
}

/// The `sh` lines that clone `branch` of `url` into `target`, with Git's
/// stderr in `$log`. A failed clone prints the one word that
/// [`clone_failure`] reads, removes `$log` and ends the script.
pub(super) fn clone_lines(branch: &str, url: &str, target: &str) -> String {
    format!(
        r#"if ! git clone --no-local --branch {branch} -- {url} {target} 2>"$log"; then
    if grep -q 'Host key verification failed' "$log"; then echo host-key
    elif grep -qiE 'permission denied|authentication failed|could not read (username|password)' "$log"; then echo authentication
    elif grep -qE 'Remote branch .* not found' "$log"; then echo branch
    else echo remote
    fi
    rm -f -- "$log"
    exit 0
fi
rm -f -- "$log"
"#,
        branch = quote(branch),
        url = quote(url),
        target = target,
    )
}

/// The `known_hosts` lines this machine's `ssh` trusts for `host`, so the
/// worker trusts the same key rather than a key it would see first.
pub(super) async fn known_host_entries(
    ssh_bin: Option<&str>,
    limit: Duration,
    host: &SshHost,
) -> String {
    let mut config = Command::new(ssh_bin.unwrap_or("ssh"));
    config.arg("-G");
    if let Some(port) = host.port {
        config.args(["-p", &port.to_string()]);
    }
    config.args(["--", &host.host]);
    let Some(config) = output(&mut config, limit).await else {
        return String::new();
    };
    let lookup = host.lookup();
    let mut entries: Vec<String> = Vec::new();
    let files = config.lines().filter_map(|line| {
        line.strip_prefix("userknownhostsfile ")
            .or_else(|| line.strip_prefix("globalknownhostsfile "))
    });
    for file in files.flat_map(str::split_whitespace) {
        if !Path::new(file).is_file() {
            continue;
        }
        let Some(found) = output(
            Command::new("ssh-keygen").args(["-F", &lookup, "-f", file]),
            limit,
        )
        .await
        else {
            continue;
        };
        for line in found.lines().map(str::trim) {
            if !line.is_empty()
                && !line.starts_with('#')
                && !line.chars().any(char::is_control)
                && !entries.iter().any(|e| e == line)
            {
                entries.push(line.to_owned());
            }
        }
    }
    entries.join("\n")
}

/// The stdout of `command` when it succeeds within `limit`. Its stderr is
/// never read: it can hold secrets of the SSH configuration.
async fn output(command: &mut Command, limit: Duration) -> Option<String> {
    command
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let output = timeout(limit, command.output()).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).ok())
        .flatten()
}

/// Why a host did not clone a repository into its workspace.
#[derive(Debug)]
pub(crate) enum CloneRefusal {
    /// The request names no usable repository.
    Invalid(String),
    /// The destination holds something other than a checkout of the
    /// repository, or a path on the way to it is no real directory. Nothing
    /// in it changed.
    Taken(String),
    /// Git could not clone, or the clone could not run.
    Failed(String),
}

/// A checkout in the workspace, and the remote its forge is read from.
pub(crate) struct Cloned {
    pub(crate) path: PathBuf,
    pub(crate) remote: String,
}

/// The workspace and the destination of a clone of `name`:
/// `~/workspace/<name>` in `home`, the home of the user this daemon runs as.
fn workspace_destination(home: &Path, name: &str) -> Result<(PathBuf, PathBuf), CloneRefusal> {
    let plain = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !plain {
        return Err(CloneRefusal::Invalid(format!(
            "{name:?} is not a repository name a directory can take"
        )));
    }
    let workspace = home.join("workspace");
    let destination = workspace.join(name);
    Ok((workspace, destination))
}

/// Make sure `workspace` is a real directory, and create it where it is
/// absent. A symbolic link is refused: a clone through it would write
/// outside the workspace.
fn real_workspace(workspace: &Path) -> Result<(), CloneRefusal> {
    let shown = workspace.display();
    match std::fs::symlink_metadata(workspace) {
        Ok(found) if found.file_type().is_symlink() => Err(CloneRefusal::Taken(format!(
            "{shown} is a symbolic link; the sync clones only into a real directory. Replace the link with a directory, then retry"
        ))),
        Ok(found) if found.is_dir() => Ok(()),
        Ok(_) => Err(CloneRefusal::Taken(format!(
            "{shown} is not a directory; the sync never changes it. Remove or move it, then retry"
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::create_dir(workspace) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    real_workspace(workspace)
                }
                Err(error) => Err(CloneRefusal::Failed(format!(
                    "clone failed: cannot create {shown}: {error}"
                ))),
            }
        }
        Err(error) => Err(CloneRefusal::Failed(format!(
            "clone failed: cannot read {shown}: {error}"
        ))),
    }
}

/// The remote of the checkout at `path` that names the forge repository of
/// `request`: the one the forge is read from (`origin`, else the only
/// remote), so the registration and each later read of the forge agree.
/// None where `path` is no top of a work tree, or that remote names another
/// repository.
async fn holds_the_repository(path: &Path, request: &CloneRepositoryRequest) -> Option<String> {
    let mut top = Command::new("git");
    top.arg("-C")
        .arg(path)
        .args(["rev-parse", "--show-toplevel"]);
    let top = output(&mut top, Duration::from_secs(10)).await?;
    if Path::new(top.trim()).canonicalize().ok()? != path.canonicalize().ok()? {
        return None;
    }
    let (remote, found) = crate::forge::checkout_remote(path).await?;
    (found.host.eq_ignore_ascii_case(&request.forge_host)
        && found.owner.eq_ignore_ascii_case(&request.owner)
        && found.name.eq_ignore_ascii_case(&request.name))
    .then_some(remote)
}

/// The word [`clone_failure`] reads, from what a failed `git clone` wrote
/// to stderr.
fn failure_word(stderr: &str) -> &'static str {
    let lower = stderr.to_lowercase();
    if stderr.contains("Host key verification failed") {
        "host-key"
    } else if [
        "permission denied",
        "authentication failed",
        "could not read username",
        "could not read password",
    ]
    .iter()
    .any(|said| lower.contains(said))
    {
        "authentication"
    } else if stderr
        .lines()
        .any(|line| line.contains("Remote branch ") && line.contains(" not found"))
    {
        "branch"
    } else {
        "remote"
    }
}

/// The `ssh` command of a clone and of the later fetches of its checkout:
/// `ssh_bin` in batch mode, with `trusted` read beside the user's own
/// `known_hosts`. It refuses a host key that no file knows, and writes no
/// `known_hosts` file, whatever the user's `ssh` configuration says.
fn ssh_command(ssh_bin: &str, trusted: Option<&Path>) -> String {
    let mut command = format!(
        "{} -o BatchMode=yes -o StrictHostKeyChecking=yes -o UpdateHostKeys=no",
        quote(ssh_bin)
    );
    if let Some(file) = trusted {
        command.push_str(&format!(
            " -o {}",
            quote(&format!(
                "UserKnownHostsFile=\"{}\" ~/.ssh/known_hosts ~/.ssh/known_hosts2",
                file.display()
            ))
        ));
    }
    command
}

/// End `group`: kill it, then wait until no process of it is left, for at
/// most `bound`. Answers whether it ended in time.
async fn end_group(group: Pid, child: Option<&mut tokio::process::Child>, bound: Duration) -> bool {
    let _ = kill_process_group(group, Signal::KILL);
    let gone = async {
        // The leader stays in the group until it is reaped.
        if let Some(child) = child {
            let _ = child.wait().await;
        }
        loop {
            match test_kill_process_group(group) {
                Err(rustix::io::Errno::SRCH) => return,
                Err(rustix::io::Errno::INTR) => continue,
                // macOS reports EPERM for a group of zombies only.
                Ok(()) | Err(rustix::io::Errno::PERM) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(_) => return,
            }
        }
    };
    timeout(bound, gone).await.is_ok()
}

/// One clone attempt: its process group while Git runs, and its staging
/// directory. Dropped before [`Attempt::finish`] — a request that is cut off
/// — it still ends the group within its bound, then removes the staging
/// directory.
struct Attempt {
    group: Option<Pid>,
    staging: Option<Staging>,
    bound: Duration,
    /// The group outlived its bound once: a process may still write to the
    /// staging directory, so it stays.
    outlived: bool,
    /// Told when the cleanup of a dropped attempt is over.
    ended: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Attempt {
    /// End the group, then remove the staging directory. Fails, and keeps
    /// the staging directory, where the group outlives its bound.
    async fn finish(mut self) -> Result<(), String> {
        let group = self.group.take();
        let staging = self.staging.take();
        cleanup(group, staging, self.bound, self.outlived).await
    }
}

/// End `group` within `bound`, then remove `staging`. A group that outlived
/// its bound, now or `before`, keeps the staging directory.
async fn cleanup(
    group: Option<Pid>,
    staging: Option<Staging>,
    bound: Duration,
    before: bool,
) -> Result<(), String> {
    let outlived = before
        || match group {
            Some(group) => !end_group(group, None, bound).await,
            None => false,
        };
    if outlived {
        tracing::warn!("a clone process group outlived its bound; its staging directory stays");
        return Err(format!(
            "the processes of the clone did not end within {bound:?}"
        ));
    }
    if let Some(staging) = staging {
        staging.remove();
    }
    Ok(())
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let group = self.group.take();
        let staging = self.staging.take();
        let ended = self.ended.take();
        if let Some(group) = group {
            let _ = kill_process_group(group, Signal::KILL);
        }
        if group.is_none() && staging.is_none() {
            return;
        }
        let (bound, before) = (self.bound, self.outlived);
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    let _ = cleanup(group, staging, bound, before).await;
                    if let Some(ended) = ended {
                        let _ = ended.send(());
                    }
                });
            }
            Err(_) => {
                if group.is_none()
                    && !before
                    && let Some(staging) = staging
                {
                    staging.remove();
                }
            }
        }
    }
}

/// A directory as it was verified: an open descriptor, so each later step
/// acts on that directory even where its path changes.
struct Workspace {
    path: PathBuf,
    dir: OwnedFd,
}

/// Open `path` as a directory, refusing a symbolic link at its end.
fn open_directory(at: impl AsFd, path: impl rustix::path::Arg) -> rustix::io::Result<OwnedFd> {
    use rustix::fs::{Mode, OFlags, openat};
    openat(
        at,
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
}

/// Whether `a` and `b` are the same file.
fn same_file(a: &rustix::fs::Stat, b: &rustix::fs::Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

impl Workspace {
    fn open(path: &Path) -> Result<Self, CloneRefusal> {
        let dir = open_directory(rustix::fs::CWD, path).map_err(|error| {
            CloneRefusal::Taken(format!(
                "{} is no real directory ({error}); the sync clones only into a real directory",
                path.display()
            ))
        })?;
        Ok(Self {
            path: path.to_owned(),
            dir,
        })
    }

    /// Whether the path still names the verified directory.
    fn unmoved(&self) -> bool {
        match (rustix::fs::lstat(&self.path), rustix::fs::fstat(&self.dir)) {
            (Ok(now), Ok(then)) => same_file(&now, &then),
            _ => false,
        }
    }
}

/// The most staging slots of one repository in one root: one per attempt
/// that runs at once, and those that an ended daemon left full.
const STAGING_SLOTS: usize = 64;

/// Whether `dir` holds no entry.
fn is_empty(dir: &OwnedFd) -> rustix::io::Result<bool> {
    for entry in rustix::fs::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The staging directory of one attempt, held open and locked: each write
/// and the removal of its content act on this directory alone, whatever
/// later takes its name.
struct Staging {
    root: Workspace,
    name: String,
    dir: OwnedFd,
    /// The `checkout` directory this attempt holds in the slot, until it is
    /// published: what Git writes goes in it.
    checkout: Option<OwnedFd>,
    /// The `keys` directory this attempt holds in the slot, empty when taken.
    keys_dir: OwnedFd,
    /// The `known_hosts` file this attempt made in its `keys` directory.
    keys: Option<OwnedFd>,
}

/// Whether the slot `dir` holds only what an attempt leaves: an empty
/// `checkout` directory and an empty `keys` directory.
fn left_clean(dir: &OwnedFd) -> rustix::io::Result<bool> {
    use rustix::fs::{AtFlags, FileType};
    for entry in rustix::fs::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        let found = rustix::fs::statat(dir, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW)?;
        let kind = FileType::from_raw_mode(found.st_mode);
        let clean = match name {
            b"checkout" | b"keys" => {
                kind == FileType::Directory && is_empty(&open_directory(dir, entry.file_name())?)?
            }
            _ => false,
        };
        if !clean {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Staging {
    /// Take a staging directory for this attempt in `root`: the first slot
    /// `.<repository>.ariadne-clone-<n>` that is a real directory, free of
    /// another attempt's lock, and holds only what an attempt leaves. A slot
    /// is made where none is there. The attempt holds the slot's lock until
    /// it ends, and its own empty `checkout` directory in it.
    fn make(root: Workspace, repository: &str) -> Result<Self, CloneRefusal> {
        let failed = |error: rustix::io::Errno| {
            CloneRefusal::Failed(format!(
                "clone failed: cannot take a staging directory in {}: {error}",
                root.path.display()
            ))
        };
        for slot in 0..STAGING_SLOTS {
            let name = format!(".{repository}.ariadne-clone-{slot}");
            match rustix::fs::mkdirat(&root.dir, name.as_str(), rustix::fs::Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(failed(error)),
            }
            // A link or a file at the name is not a slot: it stays as it is.
            let Ok(dir) = open_directory(&root.dir, name.as_str()) else {
                continue;
            };
            if rustix::fs::flock(&dir, rustix::fs::FlockOperation::NonBlockingLockExclusive)
                .is_err()
            {
                continue;
            }
            // What an attempt that did not end left, or anything else, is
            // not this attempt's: the slot stays as it is.
            if !left_clean(&dir).map_err(failed)? {
                continue;
            }
            let mut held = Vec::new();
            for part in ["checkout", "keys"] {
                match rustix::fs::mkdirat(&dir, part, rustix::fs::Mode::RWXU) {
                    Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                    Err(error) => return Err(failed(error)),
                }
                let part = open_directory(&dir, part).map_err(failed)?;
                if !is_empty(&part).map_err(failed)? {
                    break;
                }
                held.push(part);
            }
            let (Some(keys_dir), Some(checkout)) = (held.pop(), held.pop()) else {
                continue;
            };
            return Ok(Self {
                root,
                name,
                dir,
                checkout: Some(checkout),
                keys_dir,
                keys: None,
            });
        }
        Err(CloneRefusal::Failed(format!(
            "clone failed: no free staging directory in {}; remove the stale ones there, then retry",
            root.path.display()
        )))
    }

    /// The path a child process works in. On Linux it goes through the
    /// descriptor until the child starts; elsewhere it is the path in the
    /// private staging root.
    fn here(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            PathBuf::from(format!("/proc/self/fd/{}", self.dir.as_raw_fd()))
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.path()
        }
    }

    /// The path of the directory in the private staging root, for a program
    /// that reads a file of it after it starts.
    fn path(&self) -> PathBuf {
        self.root.path.join(&self.name)
    }

    /// Make `keys/known_hosts` in the slot with `bytes`, as a new file of
    /// this attempt's own, and hold it.
    fn write_keys(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        use rustix::fs::{Mode, OFlags, openat};
        let file = openat(
            &self.keys_dir,
            "known_hosts",
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?;
        let mut written = std::fs::File::from(file);
        std::io::Write::write_all(&mut written, bytes)?;
        self.keys = Some(written.into());
        Ok(())
    }

    /// The path `ssh` reads the keys of this attempt from.
    fn keys_path(&self) -> PathBuf {
        self.path().join("keys").join("known_hosts")
    }

    /// Write a new file at `relative` in the attempt's `checkout`.
    fn write(&self, relative: &str, bytes: &[u8]) -> std::io::Result<()> {
        use rustix::fs::{Mode, OFlags, openat};
        let checkout = self.checkout.as_ref().ok_or(std::io::ErrorKind::NotFound)?;
        let file = openat(
            checkout,
            relative,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?;
        std::io::Write::write_all(&mut std::fs::File::from(file), bytes)
    }

    /// Read the slot's `known_hosts` this attempt wrote.
    fn read_keys(&self) -> std::io::Result<Vec<u8>> {
        let keys = self.keys.as_ref().ok_or(std::io::ErrorKind::NotFound)?;
        let mut bytes = Vec::new();
        let mut file = std::fs::File::from(rustix::io::dup(keys)?);
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0))?;
        std::io::Read::read_to_end(&mut file, &mut bytes)?;
        Ok(bytes)
    }

    /// Whether the slot's `checkout` is still the directory this attempt
    /// holds.
    fn holds_checkout(&self) -> bool {
        let Some(checkout) = &self.checkout else {
            return false;
        };
        match (
            rustix::fs::statat(&self.dir, "checkout", rustix::fs::AtFlags::SYMLINK_NOFOLLOW),
            rustix::fs::fstat(checkout),
        ) {
            (Ok(now), Ok(then)) => same_file(&now, &then),
            _ => false,
        }
    }

    /// Undo what this attempt put in its slot, through the directories it
    /// holds: empty its `checkout` unless it was published, and its `keys`.
    /// Entries in them are unlinked, never truncated, so a file another name
    /// links to keeps its data. No name of the slot is removed, and no other
    /// entry of it is touched.
    fn remove(self) {
        let mut held = vec![&self.keys_dir];
        held.extend(self.checkout.as_ref());
        for dir in held {
            if let Err(error) = remove_tree(dir) {
                tracing::warn!(staging = %self.path().display(), %error, "cannot empty a staging directory");
            }
        }
    }
}

/// Remove each entry of `dir`, through descriptors only: no symbolic link is
/// followed.
fn remove_tree(dir: &OwnedFd) -> rustix::io::Result<()> {
    use rustix::fs::{AtFlags, FileType};
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_owned();
        if name.as_bytes() != b"." && name.as_bytes() != b".." {
            names.push(name);
        }
    }
    for name in names {
        let found = rustix::fs::statat(dir, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(found.st_mode) == FileType::Directory {
            let inner = open_directory(dir, name.as_c_str())?;
            remove_tree(&inner)?;
            rustix::fs::unlinkat(dir, name.as_c_str(), AtFlags::REMOVEDIR)?;
        } else {
            rustix::fs::unlinkat(dir, name.as_c_str(), AtFlags::empty())?;
        }
    }
    Ok(())
}

/// A rename of `from` in one directory to `to` in another, which never
/// replaces what is at `to`. A seam, so a test can stand in for a rename
/// that cannot cross file systems.
type Rename = dyn Fn(&OwnedFd, &str, &OwnedFd, &str) -> rustix::io::Result<()> + Send + Sync;

/// The rename of the daemon: `renameat2` with `RENAME_NOREPLACE`, or
/// `renameatx_np` with `RENAME_EXCL` on macOS.
fn rename_without_replacing(
    from_dir: &OwnedFd,
    from: &str,
    to_dir: &OwnedFd,
    to: &str,
) -> rustix::io::Result<()> {
    rustix::fs::renameat_with(
        from_dir,
        from,
        to_dir,
        to,
        rustix::fs::RenameFlags::NOREPLACE,
    )
}

/// Why a checkout was not published.
#[derive(Debug, PartialEq)]
enum Unpublished {
    /// Something is at the destination. It stays as it is.
    Taken,
    /// The workspace path names another directory than the verified one.
    Moved,
    Failed(rustix::io::Errno),
}

impl From<rustix::io::Errno> for Unpublished {
    fn from(error: rustix::io::Errno) -> Self {
        match error {
            rustix::io::Errno::EXIST | rustix::io::Errno::NOTEMPTY => Self::Taken,
            error => Self::Failed(error),
        }
    }
}

/// The directory of the workspace that holds the staging slots of a copy
/// across file systems. No repository name has a `+`, so no destination
/// takes it (see [`workspace_destination`]).
const COPY_SLOTS: &str = ".ariadne+clones";

/// Publish the checkout of `staging` at `name` in `workspace`, then remove
/// `staging`. One operation owns both, so the source is never removed while
/// a copy of it runs.
fn publish_owned(
    mut staging: Staging,
    workspace: &Workspace,
    name: &str,
    rename: &Rename,
) -> Result<(), Unpublished> {
    let published = publish_checkout(&mut staging, workspace, name, rename);
    staging.remove();
    published
}

/// Rename the checkout of `staging` to `name` in the verified workspace.
/// Where no rename crosses their file systems (`EXDEV`), copy it there
/// first. The workspace must still be at its path before and after.
fn publish_checkout(
    staging: &mut Staging,
    workspace: &Workspace,
    name: &str,
    rename: &Rename,
) -> Result<(), Unpublished> {
    if !workspace.unmoved() {
        return Err(Unpublished::Moved);
    }
    if !staging.holds_checkout() {
        return Err(Unpublished::Failed(rustix::io::Errno::STALE));
    }
    match rename(&staging.dir, "checkout", &workspace.dir, name) {
        // Published: it is no longer the attempt's to empty.
        Ok(()) => staging.checkout = None,
        Err(rustix::io::Errno::XDEV) => copy_and_publish(staging, workspace, name, rename)?,
        Err(error) => return Err(error.into()),
    }
    // Published in the verified directory, which no longer is at its path:
    // the checkout stays there, and nothing registers it.
    if !workspace.unmoved() {
        return Err(Unpublished::Moved);
    }
    Ok(())
}

/// Copy the checkout of `staging` into a staging slot of its own on the file
/// system of the workspace, through descriptors only, then rename it to
/// `name`. The copy's slot is emptied in each case.
fn copy_and_publish(
    staging: &Staging,
    workspace: &Workspace,
    name: &str,
    rename: &Rename,
) -> Result<(), Unpublished> {
    let from = staging
        .checkout
        .as_ref()
        .ok_or(Unpublished::Failed(rustix::io::Errno::STALE))?;
    // The slots of a copy are in one hidden directory of the workspace,
    // whose name no repository can take.
    match rustix::fs::mkdirat(&workspace.dir, COPY_SLOTS, rustix::fs::Mode::RWXU) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(error) => return Err(Unpublished::Failed(error)),
    }
    let target = Workspace {
        path: workspace.path.join(COPY_SLOTS),
        dir: open_directory(&workspace.dir, COPY_SLOTS)?,
    };
    let mut copy =
        Staging::make(target, name).map_err(|_| Unpublished::Failed(rustix::io::Errno::IO))?;
    let published = (|| {
        let to = copy
            .checkout
            .as_ref()
            .ok_or(Unpublished::Failed(rustix::io::Errno::STALE))?;
        copy_tree(from, to)?;
        rustix::fs::fchmod(to, exact_mode(rustix::fs::fstat(from)?.st_mode))?;
        if !workspace.unmoved() {
            return Err(Unpublished::Moved);
        }
        if !copy.holds_checkout() {
            return Err(Unpublished::Failed(rustix::io::Errno::STALE));
        }
        rename(&copy.dir, "checkout", &workspace.dir, name)?;
        Ok(())
    })();
    if published.is_ok() {
        copy.checkout = None;
    }
    copy.remove();
    published
}

/// The permission bits of `mode`, exactly.
fn exact_mode(mode: impl Into<u32>) -> rustix::fs::Mode {
    rustix::fs::Mode::from_bits_truncate((mode.into() & 0o7777) as _)
}

/// Copy each entry of `from` into `to`, through descriptors only: no
/// symbolic link is followed, a link is copied as a link, and each file and
/// directory takes the exact mode of its source.
fn copy_tree(from: &OwnedFd, to: &OwnedFd) -> rustix::io::Result<()> {
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, openat};
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(from)? {
        let entry = entry?;
        let name = entry.file_name().to_owned();
        if name.as_bytes() != b"." && name.as_bytes() != b".." {
            names.push(name);
        }
    }
    for name in names {
        let found = rustix::fs::statat(from, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW)?;
        match FileType::from_raw_mode(found.st_mode) {
            FileType::Directory => {
                rustix::fs::mkdirat(to, name.as_c_str(), Mode::RWXU)?;
                let inner_from = open_directory(from, name.as_c_str())?;
                let inner_to = open_directory(to, name.as_c_str())?;
                copy_tree(&inner_from, &inner_to)?;
                rustix::fs::fchmod(&inner_to, exact_mode(found.st_mode))?;
            }
            FileType::RegularFile => {
                let source = openat(
                    from,
                    name.as_c_str(),
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                )?;
                let target = openat(
                    to,
                    name.as_c_str(),
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    Mode::RUSR | Mode::WUSR,
                )?;
                let mut written = std::fs::File::from(target);
                std::io::copy(&mut std::fs::File::from(source), &mut written)
                    .map_err(|_| rustix::io::Errno::IO)?;
                rustix::fs::fchmod(&written, exact_mode(found.st_mode))?;
            }
            FileType::Symlink => {
                let target = rustix::fs::readlinkat(from, name.as_c_str(), Vec::new())?;
                rustix::fs::symlinkat(target.as_c_str(), to, name.as_c_str())?;
            }
            // Git makes nothing else in a checkout.
            _ => {}
        }
    }
    Ok(())
}

/// Publish in a blocking task that owns the staging directory: a request
/// cut off meanwhile leaves the task to end, and to remove what it owns.
fn start_publication(
    staging: Staging,
    workspace: Workspace,
    name: String,
    rename: std::sync::Arc<Rename>,
) -> tokio::task::JoinHandle<Result<(), Unpublished>> {
    tokio::task::spawn_blocking(move || publish_owned(staging, &workspace, &name, &*rename))
}

/// Run `git` in a process group of its own for at most `limit`, as part of
/// `attempt`. Answers whether it succeeded and what it wrote to stderr.
async fn run_git(
    attempt: &mut Attempt,
    git: &mut Command,
    limit: Duration,
) -> Result<(bool, String), String> {
    git.process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = git.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "git".to_owned()
        } else {
            format!("cannot start git: {error}")
        }
    })?;
    attempt.group = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw);
    let mut stderr = child.stderr.take().expect("a piped stderr");
    let mut said = Vec::new();
    let finished = timeout(limit, async {
        let (_, status) = tokio::join!(stderr.read_to_end(&mut said), child.wait());
        status
    })
    .await;
    // The group stays in the attempt until the wait is over: an attempt
    // dropped meanwhile still ends it before its staging directory goes.
    if let Some(group) = attempt.group {
        let ended = end_group(group, Some(&mut child), attempt.bound).await;
        attempt.group = None;
        if ended {
            return match finished {
                Ok(Ok(status)) => Ok((
                    status.success(),
                    String::from_utf8_lossy(&said).into_owned(),
                )),
                Ok(Err(error)) => Err(format!("cannot wait for git: {error}")),
                Err(_) => Err(format!("the clone did not finish in {limit:?}")),
            };
        }
        attempt.outlived = true;
        let ran_out = match finished {
            Err(_) => format!("the clone did not finish in {limit:?}, and "),
            Ok(_) => String::new(),
        };
        return Err(format!(
            "{ran_out}the processes of the clone did not end within {:?}",
            attempt.bound
        ));
    }
    match finished {
        Ok(Ok(status)) => Ok((
            status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )),
        Ok(Err(error)) => Err(format!("cannot wait for git: {error}")),
        Err(_) => Err(format!("the clone did not finish in {limit:?}")),
    }
}

/// Whether `url` reaches the forge repository of `request` over the network:
/// a URL that a forge names, and no local path or `file://` URL.
fn names_the_forge(url: &str, request: &CloneRepositoryRequest) -> bool {
    crate::forge::Remote::parse(url).is_some_and(|found| {
        found.host.eq_ignore_ascii_case(&request.forge_host)
            && found.owner.eq_ignore_ascii_case(&request.owner)
            && found.name.eq_ignore_ascii_case(&request.name)
    })
}

/// Put a checkout of `request` at `~/workspace/<name>` of `home`.
///
/// The URL must name the forge repository of the request. A checkout of
/// that repository already at the destination is kept, and nothing is
/// cloned. Any other content there refuses the clone and stays as it is.
///
/// Every step acts on the workspace directory as verified, through its open
/// descriptor: the clone goes to a staging directory of its own there, and
/// is published with a rename that never replaces what is at the
/// destination. Git runs with `home` as its home, in a process group that
/// ends with the attempt, also after `limit` or when the caller drops this.
///
/// The `known_hosts` lines of the request are trusted only by this clone and
/// the later fetches of its checkout, through `.git/ariadne-known-hosts` and
/// `core.sshCommand`. That command refuses an unknown host key and writes
/// no `known_hosts` file.
pub(crate) async fn clone_into_workspace(
    home: &Path,
    staging_root: &Path,
    request: &CloneRepositoryRequest,
    ssh_bin: Option<&str>,
    timeouts: &crate::timeouts::Timeouts,
) -> Result<Cloned, CloneRefusal> {
    let (workspace_path, destination) = workspace_destination(home, &request.name)?;
    let url = request.url.trim();
    if url.starts_with('-') || url.chars().any(char::is_control) || !names_the_forge(url, request) {
        return Err(CloneRefusal::Invalid(format!(
            "the Git remote URL does not name {}/{} on {}",
            request.owner, request.name, request.forge_host
        )));
    }
    let known = request.known_hosts.as_deref().unwrap_or_default().trim();
    // Each line is one `known_hosts` entry; a control character could end it early.
    if known.lines().any(|line| line.chars().any(char::is_control)) {
        return Err(CloneRefusal::Invalid(
            "a known_hosts line is not usable".into(),
        ));
    }
    let shown = destination.display().to_string();
    real_workspace(&workspace_path)?;
    let workspace = Workspace::open(&workspace_path)?;
    let taken = || {
        CloneRefusal::Taken(format!(
            "{shown} already exists and is not a checkout of {}/{}; the sync never changes it. Remove or move it, then retry",
            request.owner, request.name
        ))
    };
    match rustix::fs::statat(
        &workspace.dir,
        request.name.as_str(),
        rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
    ) {
        Ok(found) => {
            let directory = rustix::fs::FileType::from_raw_mode(found.st_mode)
                == rustix::fs::FileType::Directory;
            if directory && let Some(remote) = holds_the_repository(&destination, request).await {
                return Ok(Cloned {
                    path: destination,
                    remote,
                });
            }
            return Err(taken());
        }
        Err(rustix::io::Errno::NOENT) => {}
        Err(error) => {
            return Err(CloneRefusal::Failed(format!(
                "clone failed: cannot read {shown}: {error}"
            )));
        }
    }
    // Git writes through the absolute path of its directory, so the clone is
    // staged in the private staging root of this daemon, never in the
    // workspace: a workspace replaced meanwhile is not followed.
    let root_failed = |reason: String| {
        CloneRefusal::Failed(format!(
            "clone failed: {} cannot hold the clone ({reason}); the sync stages each clone there",
            staging_root.display()
        ))
    };
    std::fs::create_dir_all(staging_root).map_err(|error| root_failed(error.to_string()))?;
    let root =
        Workspace::open(staging_root).map_err(|_| root_failed("no real directory".into()))?;
    let mut staging = Staging::make(root, &request.name)?;
    let here = staging.here();
    let ssh = ssh_host(url);
    let trusting = ssh.is_some() && !known.is_empty();
    // `ssh` reads the keys by path once Git runs it: the path in the private
    // staging root. Written through the descriptor.
    let trusted = trusting.then(|| staging.keys_path());
    if trusting {
        staging
            .write_keys(format!("{known}\n").as_bytes())
            .map_err(|error| {
                CloneRefusal::Failed(format!(
                    "clone failed: cannot write the trusted keys: {error}"
                ))
            })?;
    }
    let mut attempt = Attempt {
        group: None,
        staging: Some(staging),
        bound: timeouts.repository_clone_end,
        outlived: false,
        ended: None,
    };
    let ssh_bin = ssh_bin.unwrap_or("ssh");
    // A command the user set for Git is theirs: it is kept as it is.
    let ours = std::env::var_os("GIT_SSH_COMMAND").is_none();
    let mut git = Command::new("git");
    git.current_dir(&here)
        .args([
            "clone",
            "--no-local",
            "--branch",
            &request.base_branch,
            "--",
            url,
            "checkout",
        ])
        .env("HOME", home)
        .env("GIT_TERMINAL_PROMPT", "0");
    if ours {
        git.env("GIT_SSH_COMMAND", ssh_command(ssh_bin, trusted.as_deref()));
    }
    let failed = |word: &str| {
        CloneRefusal::Failed(clone_failure(
            word,
            &shown,
            &request.base_branch,
            ssh.as_ref(),
            url,
        ))
    };
    let outcome = run_git(&mut attempt, &mut git, timeouts.repository_clone).await;
    let result = match outcome {
        Ok((true, _)) => {
            keep(
                &mut attempt,
                &workspace,
                home,
                request,
                trusted.as_deref(),
                ssh_bin,
                ours,
                &shown,
            )
            .await
        }
        Ok((false, said)) => Err(failed(failure_word(&said))),
        Err(word) if word == "git" => Err(failed("git")),
        Err(reason) => Err(CloneRefusal::Failed(format!("clone failed: {reason}"))),
    };
    let finished = attempt.finish().await;
    let remote = result?;
    finished.map_err(|reason| CloneRefusal::Failed(format!("clone failed: {reason}")))?;
    Ok(Cloned {
        path: destination,
        remote,
    })
}

/// Check the finished clone in the staging directory of `attempt`, keep the
/// trusted keys in it, and publish it at the destination. Answers the remote
/// its forge is read from.
#[allow(clippy::too_many_arguments)]
async fn keep(
    attempt: &mut Attempt,
    workspace: &Workspace,
    home: &Path,
    request: &CloneRepositoryRequest,
    trusted: Option<&Path>,
    ssh_bin: &str,
    ours: bool,
    shown: &str,
) -> Result<String, CloneRefusal> {
    let staging = attempt.staging.as_ref().expect("the staging directory");
    let checkout = staging.here().join("checkout");
    // The remote the forge is read from must name the repository, as each
    // later read of it will.
    let remote = match crate::forge::checkout_remote(&checkout).await {
        Some((remote, found))
            if found.host.eq_ignore_ascii_case(&request.forge_host)
                && found.owner.eq_ignore_ascii_case(&request.owner)
                && found.name.eq_ignore_ascii_case(&request.name) =>
        {
            remote
        }
        _ => {
            return Err(CloneRefusal::Failed(format!(
                "clone failed: the clone's remote does not name {}/{}",
                request.owner, request.name
            )));
        }
    };
    if let (Some(_), true) = (trusted, ours) {
        let destination = home.join("workspace").join(&request.name);
        let mut config = Command::new("git");
        config.current_dir(&checkout).args([
            "config",
            "core.sshCommand",
            &ssh_command(ssh_bin, Some(&destination.join(".git/ariadne-known-hosts"))),
        ]);
        let configured = staging
            .read_keys()
            .and_then(|keys| staging.write(".git/ariadne-known-hosts", &keys))
            .is_ok()
            && output(&mut config, Duration::from_secs(10)).await.is_some();
        if !configured {
            return Err(CloneRefusal::Failed(
                "clone failed: cannot keep the trusted keys in the checkout".into(),
            ));
        }
    }
    let staging = attempt.staging.take().expect("the staging directory");
    let target = Workspace {
        path: workspace.path.clone(),
        dir: rustix::io::dup(&workspace.dir).map_err(|error| {
            CloneRefusal::Failed(format!("clone failed: cannot publish {shown}: {error}"))
        })?,
    };
    let published = start_publication(
        staging,
        target,
        request.name.clone(),
        std::sync::Arc::new(rename_without_replacing),
    )
    .await
    .unwrap_or(Err(Unpublished::Failed(rustix::io::Errno::IO)));
    match published {
        Ok(()) => Ok(remote),
        Err(Unpublished::Taken) => Err(CloneRefusal::Taken(format!(
            "{shown} appeared during the clone; the sync never changes it. Remove or move it, then retry"
        ))),
        Err(Unpublished::Moved) => Err(CloneRefusal::Taken(format!(
            "{} changed during the clone; the sync never follows it. Make it a real directory again, then retry",
            workspace.path.display()
        ))),
        Err(Unpublished::Failed(error)) => Err(CloneRefusal::Failed(format!(
            "clone failed: cannot publish {shown}: {error}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(user: Option<&str>, host: &str, port: Option<u16>) -> Option<SshHost> {
        Some(SshHost {
            user: user.map(String::from),
            host: host.into(),
            port,
        })
    }

    #[test]
    fn ssh_remotes_name_their_server_and_others_name_none() {
        assert_eq!(
            ssh_host("git@github.com:acme/widgets.git"),
            host(Some("git"), "github.com", None)
        );
        assert_eq!(
            ssh_host("ssh://git@git.example:2222/acme/widgets.git"),
            host(Some("git"), "git.example", Some(2222))
        );
        assert_eq!(
            ssh_host("git+ssh://git.example/widgets"),
            host(None, "git.example", None)
        );
        for other in [
            "https://github.com/acme/widgets.git",
            "file:///srv/widgets",
            "/srv/widgets",
            "./widgets:old",
            "-oProxyCommand=x:path",
            "git@bad host:path",
        ] {
            assert_eq!(ssh_host(other), None, "{other}");
        }
    }

    #[test]
    fn the_lookup_and_the_command_carry_a_port_only_off_22() {
        let default = host(Some("git"), "github.com", Some(22)).unwrap();
        assert_eq!(default.lookup(), "github.com");
        assert_eq!(default.destination(), "git@github.com");
        let other = host(None, "git.example", Some(2222)).unwrap();
        assert_eq!(other.lookup(), "[git.example]:2222");
        assert_eq!(other.destination(), "git.example -p 2222");
    }

    #[test]
    fn a_host_key_failure_does_not_claim_the_source_has_no_key() {
        let ssh = host(Some("git"), "git.test", None).unwrap();
        let message = clone_failure("host-key", "/w/p", "main", Some(&ssh), "git@git.test:p");
        assert!(!message.contains("this machine has no"), "{message}");
        assert!(message.contains("ssh -T git@git.test"), "{message}");
    }

    #[test]
    fn a_failure_names_the_host_but_never_the_url_credentials() {
        let message = clone_failure(
            "authentication",
            "/w/p",
            "main",
            None,
            "https://user:token@git.example/acme/widgets.git",
        );
        assert!(message.contains("git.example"), "{message}");
        assert!(!message.contains("token"), "{message}");
    }

    fn alive(pid: &str) -> bool {
        let pid = pid
            .trim()
            .parse::<i32>()
            .ok()
            .and_then(Pid::from_raw)
            .unwrap();
        rustix::process::test_kill_process(pid).is_ok()
    }

    /// A request cut off while Git runs drops its attempt: the whole
    /// process group ends, and the staging directory goes.
    #[tokio::test]
    async fn an_attempt_cut_off_ends_its_processes_and_removes_its_staging() {
        let timeouts = crate::timeouts::Timeouts::default();
        let root = tempfile::tempdir().unwrap();
        let notes = tempfile::tempdir().unwrap();
        let staging = Staging::make(Workspace::open(root.path()).unwrap(), "widgets").unwrap();
        let name = staging.name.clone();
        staging.write("left-by-git", b"x").unwrap();
        let (ended, cleaned) = tokio::sync::oneshot::channel();
        let mut attempt = Attempt {
            group: None,
            staging: Some(staging),
            bound: timeouts.repository_clone_end,
            outlived: false,
            ended: Some(ended),
        };
        // The command says its pids through a socket once both processes run.
        let socket = notes.path().join("pids.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let mut command = Command::new("sh");
        command.arg("-c").arg(format!(
            "sleep 1000 & python3 -c 'import socket, sys; s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.sendall((sys.argv[2] + \"\\n\" + sys.argv[3] + \"\\n\").encode())' '{}' $! $$; wait",
            socket.display()
        ));
        let started = {
            let run = run_git(&mut attempt, &mut command, timeouts.repository_clone);
            tokio::pin!(run);
            let said = timeout(timeouts.repository_clone, async {
                tokio::select! {
                    _ = &mut run => panic!("the command ended on its own"),
                    accepted = listener.accept() => {
                        let (mut stream, _) = accepted.unwrap();
                        let mut said = String::new();
                        stream.read_to_string(&mut said).await.unwrap();
                        said
                    }
                }
            })
            .await
            .expect("the command started");
            said.lines().map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(started.len(), 2);
        drop(attempt);
        timeout(timeouts.repository_clone, cleaned)
            .await
            .expect("the cleanup of the dropped attempt")
            .unwrap();
        for pid in &started {
            assert!(!alive(pid), "process {pid} outlived the attempt");
        }
        assert!(slots_empty(root.path()), "the attempt's content goes");
        assert!(root.path().join(&name).is_dir(), "the slot stays");
    }

    /// The removal of a staging directory removes only that directory: a
    /// directory that took its name meanwhile stays.
    fn git(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// A real clone in a staging directory of `root`: a plain file, an
    /// executable one and a link, all committed.
    fn staged_clone(root: &Path, sources: &Path) -> Staging {
        use std::os::unix::fs::PermissionsExt;
        let source = sources.join("source");
        std::fs::create_dir_all(&source).unwrap();
        git(&source, &["init", "-q", "-b", "main"]);
        std::fs::write(source.join("plain.txt"), "plain\n").unwrap();
        std::fs::set_permissions(
            source.join("plain.txt"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        std::fs::write(source.join("run.sh"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(
            source.join("run.sh"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        std::os::unix::fs::symlink("plain.txt", source.join("link")).unwrap();
        git(&source, &["add", "-A"]);
        git(&source, &["commit", "-q", "-m", "files"]);
        let staging = Staging::make(Workspace::open(root).unwrap(), "widgets").unwrap();
        git(
            &staging.path(),
            &[
                "clone",
                "-q",
                "--no-local",
                &source.display().to_string(),
                "checkout",
            ],
        );
        staging
    }

    /// A rename that cannot cross file systems the first time it is called,
    /// and the daemon's own rename after that.
    fn across_devices(then: impl Fn() + Send + Sync + 'static) -> std::sync::Arc<Rename> {
        let first = std::sync::atomic::AtomicBool::new(true);
        std::sync::Arc::new(
            move |from_dir: &OwnedFd, from: &str, to_dir: &OwnedFd, to: &str| {
                if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    then();
                    return Err(rustix::io::Errno::XDEV);
                }
                rename_without_replacing(from_dir, from, to_dir, to)
            },
        )
    }

    /// Whether each entry of `dir`, and of its `.ariadne-clones`, is an
    /// empty staging slot.
    fn slots_empty(dir: &Path) -> bool {
        std::fs::read_dir(dir).unwrap().all(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == COPY_SLOTS {
                return slots_empty(&entry.path());
            }
            name.contains(".ariadne-clone-") && slot_clean(&entry.path())
        })
    }

    /// Whether the slot at `path` holds only an empty `checkout` and an
    /// empty `keys`, what an attempt leaves.
    fn slot_clean(path: &Path) -> bool {
        std::fs::read_dir(path).unwrap().all(|entry| {
            let entry = entry.unwrap();
            matches!(entry.file_name().to_str().unwrap(), "checkout" | "keys")
                && std::fs::read_dir(entry.path()).unwrap().count() == 0
        })
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// A rename that cannot cross file systems falls back to the copy, and
    /// the copy is a clean checkout: Git sees no change of content or mode.
    #[test]
    fn a_rename_across_file_systems_falls_back_to_a_copy_with_a_clean_checkout() {
        use std::os::unix::fs::PermissionsExt;
        let stage = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let sources = tempfile::tempdir().unwrap();
        let staging = staged_clone(stage.path(), sources.path());
        let workspace = Workspace::open(place.path()).unwrap();

        publish_owned(staging, &workspace, "widgets", &*across_devices(|| {})).unwrap();
        let copied = place.path().join("widgets");
        assert_eq!(git(&copied, &["status", "--porcelain"]), "");
        let mode = |name: &str| {
            std::fs::symlink_metadata(copied.join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("plain.txt"), 0o644);
        assert_eq!(mode("run.sh"), 0o755);
        assert_eq!(
            std::fs::read_link(copied.join("link")).unwrap(),
            Path::new("plain.txt")
        );
        assert_eq!(names(place.path()), [COPY_SLOTS, "widgets"]);
        assert!(
            slots_empty(&place.path().join(COPY_SLOTS)),
            "no copy is left"
        );
        assert!(slots_empty(stage.path()), "the source goes");
    }

    /// A workspace moved while the copy runs is not published into, and
    /// both staging directories go.
    #[test]
    fn a_workspace_moved_during_the_copy_is_not_published() {
        let stage = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let sources = tempfile::tempdir().unwrap();
        let staging = staged_clone(stage.path(), sources.path());
        let path = place.path().join("workspace");
        let moved = place.path().join("moved");
        std::fs::create_dir(&path).unwrap();
        let workspace = Workspace::open(&path).unwrap();
        let (from, to) = (path.clone(), moved.clone());
        let rename = across_devices(move || std::fs::rename(&from, &to).unwrap());

        assert_eq!(
            publish_owned(staging, &workspace, "widgets", &*rename),
            Err(Unpublished::Moved)
        );
        assert!(slots_empty(&moved), "{:?}", names(&moved));
        assert!(!path.exists());
        assert!(slots_empty(stage.path()));
    }

    /// A publication whose request is cut off during the copy still ends:
    /// the task owns the source, publishes the whole checkout and removes
    /// both staging directories.
    #[tokio::test]
    async fn a_publication_cut_off_during_the_copy_still_publishes_whole() {
        let timeouts = crate::timeouts::Timeouts::default();
        let stage = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let sources = tempfile::tempdir().unwrap();
        let staging = staged_clone(stage.path(), sources.path());
        let workspace = Workspace::open(place.path()).unwrap();
        let (reached, at_publication) = tokio::sync::oneshot::channel::<()>();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let reached = std::sync::Mutex::new(Some(reached));
        let released = std::sync::Mutex::new(released);
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let rename: std::sync::Arc<Rename> = std::sync::Arc::new(
            move |from_dir: &OwnedFd, from: &str, to_dir: &OwnedFd, to: &str| {
                if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    return Err(rustix::io::Errno::XDEV);
                }
                // The copy is over: hold here until the request is cut off.
                if let Some(reached) = reached.lock().unwrap().take() {
                    let _ = reached.send(());
                }
                let _ = released.lock().unwrap().recv();
                rename_without_replacing(from_dir, from, to_dir, to)
            },
        );
        let task = start_publication(staging, workspace, "widgets".into(), rename);
        timeout(timeouts.repository_clone, at_publication)
            .await
            .expect("the copy reached its publication")
            .unwrap();
        task.abort();
        release.send(()).unwrap();
        let published = timeout(timeouts.repository_clone, task)
            .await
            .expect("the publication ended")
            .expect("a blocking task runs to its end");
        assert_eq!(published, Ok(()));
        let copied = place.path().join("widgets");
        assert_eq!(git(&copied, &["status", "--porcelain"]), "");
        assert_eq!(names(place.path()), [COPY_SLOTS, "widgets"]);
        assert!(slots_empty(&place.path().join(COPY_SLOTS)));
        assert!(slots_empty(stage.path()));
    }

    /// A slot that is locked by another attempt, full, or no directory is
    /// skipped and stays as it is. A freed slot is taken again.
    #[test]
    fn a_staging_slot_is_taken_only_when_free_and_empty_and_never_removed() {
        let root = tempfile::tempdir().unwrap();
        let open = || Workspace::open(root.path()).unwrap();
        let held = Staging::make(open(), "widgets").unwrap();
        assert_eq!(held.name, ".widgets.ariadne-clone-0");
        std::fs::create_dir(root.path().join(".widgets.ariadne-clone-1")).unwrap();
        std::fs::write(root.path().join(".widgets.ariadne-clone-1/left"), "x").unwrap();
        std::os::unix::fs::symlink("/tmp", root.path().join(".widgets.ariadne-clone-2")).unwrap();
        let next = Staging::make(open(), "widgets").unwrap();
        assert_eq!(next.name, ".widgets.ariadne-clone-3");
        next.write("mine", b"x").unwrap();
        next.remove();
        held.remove();
        assert_eq!(
            std::fs::read_to_string(root.path().join(".widgets.ariadne-clone-1/left")).unwrap(),
            "x"
        );
        assert!(root.path().join(".widgets.ariadne-clone-2").is_symlink());
        assert!(root.path().join(".widgets.ariadne-clone-3").is_dir());
        assert_eq!(
            Staging::make(open(), "widgets").unwrap().name,
            ".widgets.ariadne-clone-0"
        );
    }

    #[test]
    fn a_staging_directory_replaced_meanwhile_is_not_removed() {
        let root = tempfile::tempdir().unwrap();
        let staging = Staging::make(Workspace::open(root.path()).unwrap(), "widgets").unwrap();
        staging.write("left-by-git", b"x").unwrap();
        let path = root.path().join(&staging.name);
        let moved = root.path().join("moved");
        std::fs::rename(&path, &moved).unwrap();
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("someone-else"), "keep").unwrap();
        staging.remove();
        assert_eq!(
            std::fs::read_to_string(path.join("someone-else")).unwrap(),
            "keep"
        );
        assert!(slot_clean(&moved), "{:?}", names(&moved));
    }

    /// Cleanup undoes only what the attempt put in its slot: a file that
    /// another process puts there meanwhile stays.
    #[test]
    fn a_file_put_in_a_slot_by_another_process_stays_after_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let mut staging = Staging::make(Workspace::open(root.path()).unwrap(), "widgets").unwrap();
        staging
            .write_keys(b"github.com ssh-ed25519 AAAA\n")
            .unwrap();
        staging.write("left-by-git", b"x").unwrap();
        let slot = root.path().join(&staging.name);
        std::fs::write(slot.join("someone-else"), "keep").unwrap();
        staging.remove();
        assert_eq!(
            std::fs::read_to_string(slot.join("someone-else")).unwrap(),
            "keep"
        );
        assert_eq!(std::fs::read_dir(slot.join("checkout")).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(slot.join("keys")).unwrap().count(), 0);
        // The slot is no longer only what an attempt leaves: no attempt takes it.
        let next = Staging::make(Workspace::open(root.path()).unwrap(), "widgets").unwrap();
        assert_ne!(next.name, staging_name(&slot));
    }

    /// A slot that holds a key file the attempt did not make is not taken,
    /// and that file and each other name linked to it keep their data.
    #[test]
    fn a_key_file_the_attempt_did_not_make_keeps_its_data() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let theirs = elsewhere.path().join("known_hosts");
        std::fs::write(&theirs, "theirs\n").unwrap();
        let first = root.path().join(".widgets.ariadne-clone-0/keys");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::hard_link(&theirs, first.join("known_hosts")).unwrap();
        let second = root.path().join(".widgets.ariadne-clone-1");
        std::fs::create_dir_all(&second).unwrap();
        std::fs::hard_link(&theirs, second.join("known_hosts")).unwrap();

        let mut staging = Staging::make(Workspace::open(root.path()).unwrap(), "widgets").unwrap();
        assert_eq!(staging.name, ".widgets.ariadne-clone-2");
        staging
            .write_keys(b"github.com ssh-ed25519 AAAA\n")
            .unwrap();
        staging.remove();
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs\n");
        assert_eq!(
            std::fs::read_to_string(first.join("known_hosts")).unwrap(),
            "theirs\n"
        );
        assert_eq!(
            std::fs::read_to_string(second.join("known_hosts")).unwrap(),
            "theirs\n"
        );
    }

    fn staging_name(slot: &Path) -> String {
        slot.file_name().unwrap().to_string_lossy().into_owned()
    }

    /// A repository may be named like the copy's directory of slots of an
    /// earlier design: the copy's directory takes a name no repository can.
    #[test]
    fn a_repository_named_like_a_slot_directory_is_published_across_file_systems() {
        let stage = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let sources = tempfile::tempdir().unwrap();
        let staging = staged_clone(stage.path(), sources.path());
        let workspace = Workspace::open(place.path()).unwrap();
        assert!(workspace_destination(place.path(), ".ariadne-clones").is_ok());
        assert!(workspace_destination(place.path(), COPY_SLOTS).is_err());
        publish_owned(
            staging,
            &workspace,
            ".ariadne-clones",
            &*across_devices(|| {}),
        )
        .unwrap();
        let copied = place.path().join(".ariadne-clones");
        assert_eq!(git(&copied, &["status", "--porcelain"]), "");
    }

    #[test]
    fn a_failed_clone_reads_as_its_cause() {
        assert_eq!(
            failure_word("Host key verification failed.\nfatal: Could not read"),
            "host-key"
        );
        assert_eq!(
            failure_word("git@x: Permission denied (publickey)."),
            "authentication"
        );
        assert_eq!(
            failure_word(
                "fatal: could not read Username for 'https://x': terminal prompts disabled"
            ),
            "authentication"
        );
        assert_eq!(
            failure_word(
                "warning: Could not find remote branch x to clone.\nfatal: Remote branch x not found in upstream origin"
            ),
            "branch"
        );
        assert_eq!(failure_word("fatal: repository not found"), "remote");
    }

    #[test]
    fn a_name_that_leaves_the_workspace_is_refused() {
        let home = Path::new("/home/me");
        assert_eq!(
            workspace_destination(home, "widgets").unwrap().1,
            Path::new("/home/me/workspace/widgets")
        );
        for name in ["", ".", "..", "a/b", "-x", "a b"] {
            assert!(
                matches!(
                    workspace_destination(home, name),
                    Err(CloneRefusal::Invalid(_))
                ),
                "{name:?}"
            );
        }
    }
}
