//! The clone of a repository from its Git remote onto a host: the clone that
//! host setup runs over SSH (037 rule 63), and the clone a host runs for the
//! sync of a repository it has no checkout of (037 rule 119).
//!
//! Both clone from the Git remote, so the checkout takes the remote's history
//! and no local edit or untracked file. Both copy the `known_hosts` lines that
//! this machine trusts for the Git host, so the host trusts the same key.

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

/// The `ssh` command that trusts the keys in `file` as well as the user's
/// own `known_hosts`, for this clone and the later fetches of its checkout.
fn trusting(file: &Path) -> String {
    format!(
        "ssh -o {}",
        quote(&format!(
            "UserKnownHostsFile=\"{}\" ~/.ssh/known_hosts ~/.ssh/known_hosts2",
            file.display()
        ))
    )
}

/// The process group of a running clone. Dropped while armed, it kills the
/// group, so a request that is cut off leaves no Git process behind.
struct Group(Option<Pid>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

/// Kill the group of `child`, reap `child`, and wait until no process of
/// the group is left, for at most five seconds.
async fn end_group(group: Pid, child: &mut tokio::process::Child) {
    let _ = kill_process_group(group, Signal::KILL);
    let _ = child.wait().await;
    let gone = async {
        loop {
            match test_kill_process_group(group) {
                Err(rustix::io::Errno::SRCH) => return,
                Err(rustix::io::Errno::INTR) => continue,
                Ok(()) | Err(rustix::io::Errno::PERM) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(_) => return,
            }
        }
    };
    let _ = timeout(Duration::from_secs(5), gone).await;
}

/// Run `command` in a process group of its own for at most `limit`. Answers
/// whether it succeeded and what it wrote to stderr. Each process of the
/// group has ended when this returns, also after the limit.
async fn run_group(command: &mut Command, limit: Duration) -> Result<(bool, String), String> {
    command
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "git".to_owned()
        } else {
            format!("cannot start git: {error}")
        }
    })?;
    let group = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or("the clone has no process id")?;
    let mut armed = Group(Some(group));
    let mut stderr = child.stderr.take().expect("a piped stderr");
    let mut said = Vec::new();
    let finished = timeout(limit, async {
        let (_, status) = tokio::join!(stderr.read_to_end(&mut said), child.wait());
        status
    })
    .await;
    end_group(group, &mut child).await;
    armed.0 = None;
    match finished {
        Ok(Ok(status)) => Ok((
            status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )),
        Ok(Err(error)) => Err(format!("cannot wait for git: {error}")),
        Err(_) => Err(format!("the clone did not finish in {limit:?}")),
    }
}

/// Put a checkout of `request` at `~/workspace/<name>` of `home`.
///
/// A checkout of the same forge repository that is already there is kept,
/// and nothing is cloned. Any other content there refuses the clone and
/// stays as it is. A clone goes to a private staging directory of its own
/// beside the destination, and is published only where the destination is
/// still free: it never replaces what another process put there. Git runs
/// with `home` as its home, in a process group that ends with the clone,
/// also after `limit` or when the caller drops this.
///
/// The `known_hosts` lines of the request are trusted only by this clone and
/// the later fetches of its checkout, through a file in its `.git`
/// directory and `core.sshCommand`. The user's own `known_hosts` is not
/// written.
pub(crate) async fn clone_into_workspace(
    home: &Path,
    request: &CloneRepositoryRequest,
    limit: Duration,
) -> Result<Cloned, CloneRefusal> {
    let (workspace, destination) = workspace_destination(home, &request.name)?;
    let url = request.url.trim();
    if url.is_empty() || url.starts_with('-') || url.chars().any(char::is_control) {
        return Err(CloneRefusal::Invalid(
            "the Git remote URL is not usable".into(),
        ));
    }
    let known = request.known_hosts.as_deref().unwrap_or_default().trim();
    // Each line is one `known_hosts` entry; a control character could end it early.
    if known.lines().any(|line| line.chars().any(char::is_control)) {
        return Err(CloneRefusal::Invalid(
            "a known_hosts line is not usable".into(),
        ));
    }
    let shown = destination.display().to_string();
    real_workspace(&workspace)?;
    match std::fs::symlink_metadata(&destination) {
        Ok(found) => {
            if !found.file_type().is_symlink()
                && let Some(remote) = holds_the_repository(&destination, request).await
            {
                return Ok(Cloned {
                    path: destination,
                    remote,
                });
            }
            return Err(CloneRefusal::Taken(format!(
                "{shown} already exists and is not a checkout of {}/{}; the sync never changes it. Remove or move it, then retry",
                request.owner, request.name
            )));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(CloneRefusal::Failed(format!(
                "clone failed: cannot read {shown}: {error}"
            )));
        }
    }
    let staging = tempfile::Builder::new()
        .prefix(&format!(".{}.ariadne-clone-", request.name))
        .tempdir_in(&workspace)
        .map_err(|error| {
            CloneRefusal::Failed(format!(
                "clone failed: cannot make a staging directory: {error}"
            ))
        })?;
    let checkout = staging.path().join("checkout");
    let ssh = ssh_host(url);
    let trusted = (ssh.is_some() && !known.is_empty()).then(|| staging.path().join("known_hosts"));
    let mut git = Command::new("git");
    git.args([
        "clone",
        "--no-local",
        "--branch",
        &request.base_branch,
        "--",
        url,
    ])
    .arg(&checkout)
    .env("HOME", home)
    .env("GIT_TERMINAL_PROMPT", "0");
    // A command the user set for Git is theirs: it is kept as it is.
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        let command = match &trusted {
            Some(file) => {
                std::fs::write(file, format!("{known}\n")).map_err(|error| {
                    CloneRefusal::Failed(format!(
                        "clone failed: cannot write the trusted keys: {error}"
                    ))
                })?;
                format!("{} -o BatchMode=yes", trusting(file))
            }
            None => "ssh -o BatchMode=yes".to_owned(),
        };
        git.env("GIT_SSH_COMMAND", command);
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
    match run_group(&mut git, limit).await {
        Ok((true, _)) => {}
        Ok((false, said)) => return Err(failed(failure_word(&said))),
        Err(word) if word == "git" => return Err(failed("git")),
        Err(reason) => return Err(CloneRefusal::Failed(format!("clone failed: {reason}"))),
    }
    if let Some(file) = &trusted
        && std::env::var_os("GIT_SSH_COMMAND").is_none()
    {
        let kept = checkout.join(".git/ariadne-known-hosts");
        let published = destination.join(".git/ariadne-known-hosts");
        let mut config = Command::new("git");
        config
            .arg("-C")
            .arg(&checkout)
            .args(["config", "core.sshCommand", &trusting(&published)]);
        let configured = std::fs::copy(file, &kept).is_ok()
            && output(&mut config, Duration::from_secs(10)).await.is_some();
        if !configured {
            return Err(CloneRefusal::Failed(
                "clone failed: cannot keep the trusted keys in the checkout".into(),
            ));
        }
    }
    // Publish without replacing: the destination is made here, and is
    // replaced only while it is still the empty directory this made.
    match std::fs::create_dir(&destination) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(CloneRefusal::Taken(format!(
                "{shown} appeared during the clone; the sync never changes it. Remove or move it, then retry"
            )));
        }
        Err(error) => {
            return Err(CloneRefusal::Failed(format!(
                "clone failed: cannot create {shown}: {error}"
            )));
        }
    }
    if let Err(error) = std::fs::rename(&checkout, &destination) {
        // Removes the directory only while it is still empty, as made here.
        let _ = std::fs::remove_dir(&destination);
        return Err(CloneRefusal::Taken(format!(
            "{shown} changed during the clone ({error}); the sync never changes it. Remove or move it, then retry"
        )));
    }
    Ok(Cloned {
        path: destination,
        remote: "origin".into(),
    })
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
