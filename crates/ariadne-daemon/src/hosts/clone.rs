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
    /// repository. Nothing in it changed.
    Taken(String),
    /// Git could not clone, or the clone could not run.
    Failed(String),
}

/// The destination of a clone of `request`: `~/workspace/<name>` in
/// `home`, the home of the user this daemon runs as.
fn workspace_destination(home: &Path, name: &str) -> Result<PathBuf, CloneRefusal> {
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
    Ok(home.join("workspace").join(name))
}

/// Whether `path` is the top of a Git work tree with a remote on the forge
/// repository `request` names.
async fn holds_the_repository(path: &Path, request: &CloneRepositoryRequest) -> bool {
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(path).args(args);
        command
    };
    let limit = Duration::from_secs(10);
    let Some(top) = output(&mut git(&["rev-parse", "--show-toplevel"]), limit).await else {
        return false;
    };
    let same_top = match (Path::new(top.trim()).canonicalize(), path.canonicalize()) {
        (Ok(top), Ok(path)) => top == path,
        _ => false,
    };
    if !same_top {
        return false;
    }
    let Some(remotes) = output(&mut git(&["remote"]), limit).await else {
        return false;
    };
    for remote in remotes.lines() {
        let key = format!("remote.{remote}.url");
        let Some(url) = output(&mut git(&["config", "--get", &key]), limit).await else {
            continue;
        };
        if let Some(found) = crate::forge::Remote::parse(&url)
            && found.host.eq_ignore_ascii_case(&request.forge_host)
            && found.owner.eq_ignore_ascii_case(&request.owner)
            && found.name.eq_ignore_ascii_case(&request.name)
        {
            return true;
        }
    }
    false
}

/// Put a checkout of `request` at `~/workspace/<name>` of `home`, and answer
/// its path. A checkout of the same forge repository that is already there
/// is kept, and nothing is cloned. Any other content there refuses the clone
/// and stays as it is. A clone goes to a staging directory beside the
/// destination first, so a clone that fails or is cut off leaves no partial
/// checkout at the destination.
pub(crate) async fn clone_into_workspace(
    home: &Path,
    request: &CloneRepositoryRequest,
    limit: Duration,
) -> Result<PathBuf, CloneRefusal> {
    let destination = workspace_destination(home, &request.name)?;
    let url = request.url.trim();
    if url.is_empty() || url.starts_with('-') || url.chars().any(char::is_control) {
        return Err(CloneRefusal::Invalid(
            "the Git remote URL is not usable".into(),
        ));
    }
    let shown = destination.display().to_string();
    if std::fs::symlink_metadata(&destination).is_ok() {
        if holds_the_repository(&destination, request).await {
            return Ok(destination);
        }
        return Err(CloneRefusal::Taken(format!(
            "{shown} already exists and is not a checkout of {}/{}; the sync never changes it. Remove or move it, then retry",
            request.owner, request.name
        )));
    }
    let workspace = destination.parent().expect("a workspace directory");
    let staging = workspace.join(format!(".{}.ariadne-clone", request.name));
    let ssh = ssh_host(url);
    let lookup = ssh.as_ref().map(SshHost::lookup).unwrap_or_default();
    let known = request.known_hosts.as_deref().unwrap_or_default();
    // Each line is one `known_hosts` entry; a control character could end it early.
    if known.lines().any(|line| line.chars().any(char::is_control)) {
        return Err(CloneRefusal::Invalid(
            "a known_hosts line is not usable".into(),
        ));
    }
    let script = format!(
        r#"set -eu
umask 077
export GIT_TERMINAL_PROMPT=0
export GIT_SSH_COMMAND="${{GIT_SSH_COMMAND:-ssh -oBatchMode=yes}}"
command -v git >/dev/null 2>&1 || {{ echo git; exit 0; }}
staging={staging}
destination={destination}
mkdir -p -- {workspace}
rm -rf -- "$staging"
{trust}log="$staging.log"
{clone}if [ -e "$destination" ] || [ -L "$destination" ]; then
    rm -rf -- "$staging"
    echo destination
    exit 0
fi
mv -- "$staging" "$destination"
echo cloned
"#,
        staging = quote(&staging.display().to_string()),
        destination = quote(&shown),
        workspace = quote(&workspace.display().to_string()),
        trust = trust_lines(known, &lookup),
        clone = clone_lines(&request.base_branch, url, "\"$staging\""),
    );
    let mut command = Command::new("sh");
    command.arg("-c").arg(&script).env("HOME", home);
    let outcome = output(&mut command, limit)
        .await
        .ok_or_else(|| CloneRefusal::Failed("clone failed: the clone did not finish".into()))?;
    match outcome.lines().last().unwrap_or_default().trim() {
        "cloned" => Ok(destination),
        "destination" => Err(CloneRefusal::Taken(format!(
            "{shown} appeared during the clone; the sync never changes it. Remove or move it, then retry"
        ))),
        outcome => Err(CloneRefusal::Failed(clone_failure(
            outcome,
            &shown,
            &request.base_branch,
            ssh.as_ref(),
            url,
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

    #[test]
    fn a_name_that_leaves_the_workspace_is_refused() {
        let home = Path::new("/home/me");
        assert_eq!(
            workspace_destination(home, "widgets").unwrap(),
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
