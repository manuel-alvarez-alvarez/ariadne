//! GitManager: repo validation, worktrees, branches, merge verification,
//! diffs.
//!
//! Shells out to `git` — worktree support in libgit2/gitoxide is weak and the
//! CLI is the canonical implementation.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::OwnedMutexGuard;

use ariadne_store::MergeConflict;

use crate::keyed_lock::KeyedLocks;

static WORKTREE_REGISTRATIONS: LazyLock<KeyedLocks<PathBuf>> = LazyLock::new(KeyedLocks::default);
/// One create at a time looks up or makes a named base in a common directory.
static NAMED_BASES: LazyLock<KeyedLocks<PathBuf>> = LazyLock::new(KeyedLocks::default);

/// Git's own hash of the empty tree: the "before" of a branch that starts from
/// no commit at all.
pub(crate) const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Debug, Clone, Default)]
pub struct GitManager;

/// The visible start error of a worker that cannot fetch a named base.
#[derive(Debug, thiserror::Error)]
#[error("cannot fetch base branch {base} from {remote}")]
pub(crate) struct WorkerBaseFetch {
    base: String,
    remote: String,
}

/// The named base of a create, from [`GitManager::take_base`]. Until it is
/// dropped, no other create looks up or makes a base in the same checkout: so
/// a create that takes its branch back never takes the base of another.
#[derive(Debug)]
pub(crate) struct NamedBase {
    repo: PathBuf,
    branch: String,
    /// The commit the create made the branch at. None = it was there already.
    made_at: Option<String>,
    _lock: OwnedMutexGuard<()>,
}

/// What a diff shows of the change: all of it, or `--stat` of it, narrowed
/// to one path where `path` is given (reviewing-a-request).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DiffView<'a> {
    pub stat: bool,
    /// The file name, byte for byte.
    pub path: Option<&'a [u8]>,
    /// Name renamed files as [`path_name`] does, not as they are.
    pub quoted: bool,
}

/// The entries of a NUL-separated git listing, as text.
fn paths(listing: &[u8]) -> Vec<String> {
    listing
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

/// One path a change touches, as [`GitManager::changed_paths`] lists it.
#[derive(Debug, Clone)]
pub(crate) struct ChangedPath {
    /// Git's status letter: `A`, `M`, `D`, `R` or `T`.
    pub status: char,
    /// The name ([`path_name`]) of the path after the change; of the deleted
    /// path for `D`.
    pub path: String,
    /// The path before a rename.
    pub from_path: Option<String>,
    /// The file mode before the change.
    pub old_mode: String,
}

/// One entry of a commit's tree.
#[derive(Debug, Clone)]
pub(crate) struct TreeFile {
    pub mode: String,
    pub oid: String,
    pub path: String,
}

impl TreeFile {
    /// Whether the entry holds contents of its own: a file or a symlink, not
    /// a directory or a submodule.
    pub(crate) fn is_blob(&self) -> bool {
        self.mode != "040000" && self.mode != "160000"
    }
}

/// The name a path of Git's is served by: the path itself, or, where it is not
/// UTF-8 or starts with `"`, the path quoted as Git quotes it, so that two
/// paths never share a name and [`path_bytes`] reads each one back.
fn path_name(path: &[u8]) -> String {
    if !path.starts_with(b"\"")
        && let Ok(name) = std::str::from_utf8(path)
    {
        return name.to_string();
    }
    let mut name = String::from("\"");
    for &byte in path {
        match byte {
            b'"' | b'\\' => name.extend(['\\', byte as char]),
            b' '..=b'~' => name.push(byte as char),
            _ => name.push_str(&format!("\\{byte:03o}")),
        }
    }
    name.push('"');
    name
}

/// The path `name` stands for: the bytes a quoted name spells, else `name`
/// as it is. Reads every escape Git writes.
pub(crate) fn path_bytes(name: &str) -> Vec<u8> {
    unquoted(name).unwrap_or_else(|| name.as_bytes().to_vec())
}

fn unquoted(name: &str) -> Option<Vec<u8>> {
    let mut rest = name.strip_prefix('"')?.strip_suffix('"')?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            path.push(byte);
            continue;
        }
        path.push(match rest.next()? {
            b'a' => 0x07,
            b'b' => 0x08,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 0x0b,
            b'f' => 0x0c,
            b'r' => b'\r',
            byte @ (b'"' | b'\\') => byte,
            first @ b'0'..=b'3' => {
                let digit = |byte: u8| matches!(byte, b'0'..=b'7').then(|| byte - b'0');
                (first - b'0') * 64 + digit(rest.next()?)? * 8 + digit(rest.next()?)?
            }
            _ => return None,
        });
    }
    Some(path)
}

/// The file `path` names, as Git holds it: `./a//b` and `a/b` name one file.
fn normal_path(path: &[u8]) -> Vec<u8> {
    let parts: Vec<&[u8]> = path
        .split(|byte| *byte == b'/')
        .filter(|part| !part.is_empty() && *part != b".")
        .collect();
    parts.join(&b'/')
}

impl DiffView<'_> {
    /// `git diff` arguments for `revs`: the options, the revisions, then
    /// the paths after `--` so a leading `-` is data. Paths match literally,
    /// and `--stat` names each file in full so a caller can pass it back.
    fn args(&self, revs: &[&str], paths: &[&str]) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["--literal-pathspecs".into(), "diff".into()];
        if self.stat {
            args.push("--stat=100000,100000".into());
        }
        args.push("--end-of-options".into());
        args.extend(revs.iter().map(OsString::from));
        if !paths.is_empty() {
            args.push("--".into());
            args.extend(
                paths
                    .iter()
                    .map(|name| OsString::from_vec(path_bytes(name))),
            );
        }
        args
    }
}

impl GitManager {
    /// `git diff` of `revs` in `dir`, narrowed by `view`. A path that is a
    /// rename carries its other name too, so Git still sees the rename, and
    /// a `--stat` lists each rename's names, since its own label is no path.
    async fn view_diff(&self, dir: &Path, revs: &[&str], view: DiffView<'_>) -> Result<String> {
        let wanted = view.path.map(normal_path);
        let wanted = wanted
            .filter(|path| !path.is_empty())
            .map(|path| path_name(&path));
        let path = wanted.as_deref();
        if path.is_none() && !view.stat {
            return self.git_text(dir, &view.args(revs, &[])).await;
        }
        let changes = self.changes(dir, revs).await?;
        let mut paths: Vec<&str> = path.into_iter().collect();
        let mut renames = Vec::new();
        for change in &changes {
            let from = change.from_path.as_deref();
            let files = from.into_iter().chain([change.path.as_str()]);
            if let Some(path) = path {
                if !files.clone().any(|file| file == path) {
                    continue;
                }
                paths.extend(files.filter(|file| *file != path));
            }
            if let Some(from) = from {
                let shown = |name: &str| match view.quoted {
                    true => name.to_string(),
                    false => String::from_utf8_lossy(&path_bytes(name)).into_owned(),
                };
                renames.push(format!("{} => {}", shown(from), shown(&change.path)));
            }
        }
        let mut diff = self.git_text(dir, &view.args(revs, &paths)).await?;
        if view.stat && !renames.is_empty() {
            if !diff.ends_with('\n') {
                diff.push('\n');
            }
            diff.push_str("renamed (pass the new name as path):\n");
            for rename in renames {
                diff.push_str(&format!(" {rename}\n"));
            }
        }
        Ok(diff)
    }

    /// The paths `revs` change, renames found.
    async fn changes(&self, dir: &Path, revs: &[&str]) -> Result<Vec<ChangedPath>> {
        let mut args = vec!["--literal-pathspecs", "diff", "--raw", "-M", "-z"];
        args.push("--end-of-options");
        args.extend(revs);
        let listing = self.git_bytes(dir, &args).await?;
        let mut fields = listing.split(|byte| *byte == 0);
        let mut changes = Vec::new();
        // `:<old mode> <new mode> <old id> <new id> <status>`, then the path,
        // or the two paths of a rename.
        while let Some(header) = fields.next().and_then(|field| field.strip_prefix(b":")) {
            let header = String::from_utf8_lossy(header);
            let mut parts = header.split(' ');
            let old_mode = parts.next().unwrap_or_default().to_string();
            let status = parts
                .nth(3)
                .and_then(|status| status.chars().next())
                .with_context(|| format!("unreadable diff entry: {header}"))?;
            let mut name = || {
                fields
                    .next()
                    .map(path_name)
                    .with_context(|| format!("diff entry without a path: {header}"))
            };
            let (from_path, path) = match status {
                'R' | 'C' => (Some(name()?), name()?),
                _ => (None, name()?),
            };
            changes.push(ChangedPath {
                status,
                path,
                from_path,
                old_mode,
            });
        }
        Ok(changes)
    }

    /// The paths `head` changes against `base`, as
    /// [`diff`](Self::diff) reads the two.
    pub(crate) async fn changed_paths(
        &self,
        repo: &Path,
        base: &str,
        head: &str,
    ) -> Result<Vec<ChangedPath>> {
        let revs = self.change_revs(repo, base, head).await;
        let revs: Vec<&str> = revs.iter().map(String::as_str).collect();
        self.changes(repo, &revs).await
    }

    /// The revisions `git diff` reads the change of `head` against `base` by:
    /// `base...head`, or the empty tree and `head` where the two share no
    /// commit.
    async fn change_revs(&self, repo: &Path, base: &str, head: &str) -> Vec<String> {
        match self.merge_base(repo, base, head).await {
            Some(_) => vec![format!("{base}...{head}")],
            None => vec![EMPTY_TREE.to_string(), head.to_string()],
        }
    }

    /// The commit `base` and `head` part at, where they share one.
    pub(crate) async fn merge_base(&self, repo: &Path, base: &str, head: &str) -> Option<String> {
        self.git(repo, &["merge-base", "--end-of-options", base, head])
            .await
            .ok()
    }

    /// The full sha of the commit `rev` names.
    pub(crate) async fn commit_id(&self, repo: &Path, rev: &str) -> Result<String> {
        let commit = format!("{rev}^{{commit}}");
        self.git(
            repo,
            &["rev-parse", "--verify", "--end-of-options", &commit],
        )
        .await
    }

    /// Every file of `commit`'s tree.
    pub(crate) async fn tree_files(&self, repo: &Path, commit: &str) -> Result<Vec<TreeFile>> {
        let listing = self
            .git_bytes(repo, &["ls-tree", "-r", "-z", "--full-tree", commit])
            .await?;
        Ok(parse_tree(&listing))
    }

    /// Every tracked file of the checkout at `dir`, and every untracked one
    /// that Git does not ignore, relative to `dir`. A tracked file can be
    /// gone from the disk. A path that is not UTF-8 is left out.
    pub(crate) async fn checkout_files(&self, dir: &Path) -> Result<Vec<String>> {
        let args = ["ls-files", "-z", "--cached", "--others"];
        let listing = self
            .git_bytes(dir, &[&args[..], &["--exclude-standard"]].concat())
            .await?;
        Ok(listing
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .filter_map(|path| String::from_utf8(path.to_vec()).ok())
            .collect())
    }

    /// What stands at `path` in `commit`'s tree. `path` is a file name as
    /// Git holds it.
    pub(crate) async fn tree_entry(
        &self,
        repo: &Path,
        commit: &str,
        path: &[u8],
    ) -> Result<Option<TreeFile>> {
        let path = normal_path(path);
        if path.is_empty() {
            return Ok(None);
        }
        let mut args: Vec<OsString> = ["--literal-pathspecs", "ls-tree", "-z", "--full-tree"]
            .map(OsString::from)
            .to_vec();
        args.extend([commit.into(), "--".into()]);
        args.push(OsString::from_vec(path.clone()));
        let listing = self.git_bytes(repo, &args).await?;
        Ok(parse_tree(&listing)
            .into_iter()
            .find(|file| file.path == path_name(&path)))
    }

    /// The size in bytes of the blob `oid`.
    pub(crate) async fn blob_size(&self, repo: &Path, oid: &str) -> Result<u64> {
        Ok(self.git(repo, &["cat-file", "-s", oid]).await?.parse()?)
    }

    /// The first `length` bytes of the blob `oid`, as they are stored. The
    /// rest of a larger blob is never read into memory.
    pub(crate) async fn blob_start(&self, repo: &Path, oid: &str, length: u64) -> Result<Vec<u8>> {
        let mut child = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["cat-file", "blob", oid])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("git could not start")?;
        let stdout = child.stdout.take().context("git has no output")?;
        let mut bytes = Vec::new();
        stdout.take(length).read_to_end(&mut bytes).await?;
        if (bytes.len() as u64) < length {
            bail!("git cat-file cut the blob {oid} short");
        }
        Ok(bytes)
    }

    /// Whether `branch` holds a commit `base` does not, and the worktree is
    /// clean.
    ///
    /// A `base` nobody has committed to yet is unborn, and no range can be
    /// cut from it (`rev-list base..branch` fails): the count is of `branch`
    /// alone then, since every commit on it is one `base` does not have.
    pub async fn committed_clean(
        &self,
        repo: &Path,
        worktree: &Path,
        base: &str,
        branch: &str,
    ) -> Result<bool> {
        let (ahead, clean) = self.ahead_and_clean(repo, worktree, base, branch).await?;
        Ok(ahead > 0 && clean)
    }

    /// Whether `branch` holds no commit `base` does not, and the worktree is
    /// clean: the task has nothing to land, because its work is on `base`
    /// already.
    pub async fn nothing_past_base(
        &self,
        repo: &Path,
        worktree: &Path,
        base: &str,
        branch: &str,
    ) -> Result<bool> {
        let (ahead, clean) = self.ahead_and_clean(repo, worktree, base, branch).await?;
        Ok(ahead == 0 && clean)
    }

    /// The count of commits on `branch` that `base` does not hold, and
    /// whether the worktree is clean.
    async fn ahead_and_clean(
        &self,
        repo: &Path,
        worktree: &Path,
        base: &str,
        branch: &str,
    ) -> Result<(u64, bool)> {
        let range = match self.has_commit(repo, base).await? {
            true => format!("{base}..{branch}"),
            false => branch.to_string(),
        };
        let ahead = self
            .git(repo, &["rev-list", "--count", "--end-of-options", &range])
            .await?;
        let status = self.git(worktree, &["status", "--porcelain"]).await?;
        Ok((ahead.trim().parse::<u64>()?, status.trim().is_empty()))
    }

    async fn git(&self, repo: &Path, args: &[&str]) -> Result<String> {
        // Git exposes a registration directory before its commondir file exists.
        // Serialize metadata readers and writers for this common directory only.
        let _registration = if args.first() == Some(&"worktree") {
            let output = Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
                .output()
                .await?;
            if !output.status.success() {
                bail!(
                    "cannot locate git common directory: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            let common = std::fs::canonicalize(String::from_utf8(output.stdout)?.trim())?;
            Some(WORKTREE_REGISTRATIONS.lock(common).await)
        } else {
            None
        };
        let mut command = Command::new("git");
        // No command that talks to a remote waits for a person to type.
        if matches!(args.first(), Some(&("fetch" | "ls-remote" | "push"))) {
            command.env("GIT_TERMINAL_PROMPT", "0");
        }
        let output = command
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .await
            .context("git could not start")?;
        if !output.status.success() {
            bail!(
                "git {} failed in {}: {}",
                args.join(" "),
                repo.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// What `git <args>` writes, untouched: a path is bytes, and need not be
    /// UTF-8.
    async fn git_bytes(&self, repo: &Path, args: &[impl AsRef<OsStr>]) -> Result<Vec<u8>> {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .await
            .context("git could not start")?;
        if !output.status.success() {
            bail!(
                "git failed in {}: {}",
                repo.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(output.stdout)
    }

    /// [`git_bytes`](Self::git_bytes) as trimmed text.
    async fn git_text(&self, repo: &Path, args: &[impl AsRef<OsStr>]) -> Result<String> {
        let output = self.git_bytes(repo, args).await?;
        Ok(String::from_utf8_lossy(&output).trim().to_string())
    }

    /// Create a task worktree on `branch` (created at `base` when new).
    ///
    /// A repository nobody has committed to yet has an unborn base branch,
    /// which no commit can be cut from: the task branch starts unborn as well,
    /// and the first column's first commit is the repository's first commit.
    pub async fn add_worktree(
        &self,
        repo: &Path,
        worktree: &Path,
        branch: &str,
        base: &str,
    ) -> Result<()> {
        let wt = worktree.display().to_string();
        if self.branch_exists(repo, branch).await? {
            // Respawn after a crash: reuse the existing task branch.
            self.git(repo, &["worktree", "add", "--", &wt, branch])
                .await?;
        } else if self.branch_exists(repo, base).await? {
            self.git(repo, &["worktree", "add", "-b", branch, "--", &wt, base])
                .await?;
        } else {
            self.git(
                repo,
                &["worktree", "add", "--orphan", "-b", branch, "--", &wt],
            )
            .await?;
        }
        Ok(())
    }

    /// Create a linked task's branch at the remote base. A task with a named
    /// base also checks that the remote still has it when reattaching a branch.
    pub(crate) async fn add_linked_worktree(
        &self,
        repo: &Path,
        worktree: &Path,
        branch: &str,
        base: &str,
        remote: &str,
        named_base: bool,
    ) -> Result<()> {
        let wt = worktree.display().to_string();
        let existing = self.branch_exists(repo, branch).await?;
        let start = if named_base || !existing {
            let fetched = self.fetch_task_base(repo, remote, base).await;
            if named_base {
                fetched.with_context(|| WorkerBaseFetch {
                    base: base.into(),
                    remote: remote.into(),
                })?
            } else {
                fetched?
            }
        } else {
            String::new()
        };
        if existing {
            self.git(repo, &["worktree", "add", "--", &wt, branch])
                .await?;
        } else {
            self.git(repo, &["worktree", "add", "-b", branch, "--", &wt, &start])
                .await?;
        }
        Ok(())
    }

    /// Start `branch` afresh for a task that moved here (hosts): at the tip
    /// that `remote` has for it, where the remote carries the branch.
    /// Otherwise the local branch goes, and the next worktree cuts it from
    /// the base branch. A checkout with no such remote has nothing pushed.
    pub(crate) async fn restart_branch(
        &self,
        repo: &Path,
        branch: &str,
        remote: &str,
    ) -> Result<()> {
        let has_remote = self
            .git(repo, &["remote", "get-url", "--end-of-options", remote])
            .await
            .is_ok();
        if has_remote
            && self
                .remote_branch_tip(repo, remote, branch)
                .await?
                .is_some()
        {
            let tip = self.fetch_task_base(repo, remote, branch).await?;
            self.git(
                repo,
                &["branch", "--force", "--end-of-options", branch, &tip],
            )
            .await?;
        } else if self.branch_exists(repo, branch).await? {
            self.delete_branch(repo, branch).await?;
        }
        Ok(())
    }

    /// Fetch `base` from `remote` into `refs/remotes/<remote>/<base>` alone,
    /// and answer its commit. A checkout with no such remote has nothing to
    /// fetch: `None`, and the caller falls back to the refs it has
    /// (reviewing-a-request).
    pub(crate) async fn fetch_remote_base(
        &self,
        repo: &Path,
        remote: &str,
        base: &str,
    ) -> Result<Option<String>> {
        if self
            .git(repo, &["remote", "get-url", "--end-of-options", remote])
            .await
            .is_err()
        {
            return Ok(None);
        }
        self.fetch_task_base(repo, remote, base).await.map(Some)
    }

    /// Pin the fetched base by commit. Use its own tracking ref so another
    /// fetch on the same checkout cannot replace the result in `FETCH_HEAD`.
    async fn fetch_task_base(&self, repo: &Path, remote: &str, base: &str) -> Result<String> {
        if !self.is_valid_branch_name(repo, base).await? {
            bail!("not a valid branch name: {base}");
        }
        let tracking_ref = format!("refs/remotes/{remote}/{base}");
        self.git(
            repo,
            &[
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--refmap=",
                "--end-of-options",
                remote,
                &format!("+refs/heads/{base}:{tracking_ref}"),
            ],
        )
        .await?;
        self.git(
            repo,
            &[
                "rev-parse",
                "--verify",
                &format!("{tracking_ref}^{{commit}}"),
            ],
        )
        .await
    }

    /// Create a detached worktree at `reference`, for a session that reviews
    /// a request (reviewing-a-request): two worktrees cannot share a branch.
    pub async fn add_detached_worktree(
        &self,
        repo: &Path,
        worktree: &Path,
        reference: &str,
    ) -> Result<()> {
        let wt = worktree.display().to_string();
        self.git(repo, &["worktree", "add", "--detach", "--", &wt, reference])
            .await?;
        Ok(())
    }

    /// Create a worktree on a fresh local `branch` cut at `at`, for a
    /// session that keeps a request of the user's own by hand
    /// (babysitting-a-request-by-hand): unlike [`Self::add_detached_worktree`]
    /// this worktree commits and pushes, so it needs a branch of its own rather
    /// than a detached head. `-B` rather than `-b`: an earlier cleanup that
    /// removed the worktree but failed to delete the branch (its own error is
    /// swallowed, and the next ask retries) must not leave this call refusing
    /// to recreate either, since nothing but a keeper ever commits there — a
    /// fresh worktree always starts the branch over at the head given here.
    pub async fn add_worktree_at(
        &self,
        repo: &Path,
        worktree: &Path,
        branch: &str,
        at: &str,
    ) -> Result<()> {
        let wt = worktree.display().to_string();
        self.git(repo, &["worktree", "add", "-B", branch, "--", &wt, at])
            .await?;
        Ok(())
    }

    /// Move a detached worktree to a new detached position, e.g. the head of
    /// a request on its next push (reviewing-a-request).
    ///
    /// Whatever the session left in the tree is thrown away first. The tree
    /// is read-only by contract, but a session that proves a test fails by
    /// breaking the code leaves edits behind, and a plain checkout refuses to
    /// overwrite them: the tree then never moves again, and the session is
    /// never started for the next round. Ignored files — build caches — stay.
    pub async fn checkout_detached(&self, worktree: &Path, reference: &str) -> Result<()> {
        // `--` means a pathspec to `checkout`, not an end of options, so a
        // bare `reference` beginning with `-` needs `--end-of-options`
        // instead: the option `diff` and the others above it use.
        self.git(
            worktree,
            &[
                "checkout",
                "--force",
                "--detach",
                "--end-of-options",
                reference,
            ],
        )
        .await?;
        self.git(worktree, &["clean", "-fd"]).await?;
        Ok(())
    }

    pub async fn remove_worktree(&self, repo: &Path, worktree: &Path) -> Result<()> {
        let wt = worktree.display().to_string();
        self.git(repo, &["worktree", "remove", "--force", "--", &wt])
            .await?;
        Ok(())
    }

    /// Remove a worktree only where Git agrees that nothing is lost: one
    /// with a changed or an untracked file, or a locked one, is refused.
    pub(crate) async fn remove_clean_worktree(&self, repo: &Path, worktree: &Path) -> Result<()> {
        let wt = worktree.display().to_string();
        self.git(repo, &["worktree", "remove", "--", &wt]).await?;
        Ok(())
    }

    /// The worktrees of `repo` that have `branch` checked out, the main
    /// checkout included: what makes Git refuse to delete the branch. One
    /// that is gone from disk but not pruned is among them.
    pub(crate) async fn worktrees_on_branch(
        &self,
        repo: &Path,
        branch: &str,
    ) -> Result<Vec<PathBuf>> {
        let listed = self.git(repo, &["worktree", "list", "--porcelain"]).await?;
        Ok(worktrees_on_branch(&listed, branch))
    }

    pub(crate) async fn prune_worktrees(&self, repo: &Path) -> Result<()> {
        self.git(repo, &["worktree", "prune"]).await?;
        Ok(())
    }

    /// The URL a configured remote is pushed to, which a separate
    /// `pushurl` may set away from the one it is fetched from: a fork's
    /// own remote is built from this one, whether it is fetched or
    /// pushed — the keeper needs authenticated transport for either, and
    /// this is the URL the user's credentials are actually set up for
    /// (babysitting-a-request-by-hand).
    pub(crate) async fn remote_push_url(&self, repo: &Path, remote: &str) -> Result<String> {
        self.git(repo, &["remote", "get-url", "--push", remote])
            .await
    }

    /// Whether `branch` is a valid branch name (`git check-ref-format
    /// --branch`), rather than revision syntax such as `main~1` or `HEAD`
    /// that `rev-parse --verify refs/heads/<branch>` would otherwise accept
    /// as if it named a branch. So is `@{-1}`, which that command accepts
    /// and answers with the name it stands for.
    pub(crate) async fn is_valid_branch_name(&self, repo: &Path, branch: &str) -> Result<bool> {
        Ok(self
            .git(repo, &["check-ref-format", "--branch", branch])
            .await
            .is_ok_and(|name| name == branch))
    }

    pub async fn branch_exists(&self, repo: &Path, branch: &str) -> Result<bool> {
        let args = [
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("refs/heads/{branch}"),
        ];
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .await
            .context("git could not start")?;
        if output.status.success() {
            return Ok(true);
        }
        if output.status.code() == Some(1) {
            return Ok(false);
        }
        bail!(
            "git {} failed in {}: {}",
            args.join(" "),
            repo.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
    }

    /// Whether work can start from `base`: the checkout has the branch, or it
    /// is the unborn base branch of the repository, which HEAD names before the
    /// first commit.
    pub(crate) async fn has_base(
        &self,
        repo: &Path,
        base: &str,
        repository_base: &str,
    ) -> Result<bool> {
        Ok(self.branch_exists(repo, base).await?
            || (base == repository_base
                && self.current_branch(repo).await.ok().as_deref() == Some(base)))
    }

    /// Make the named base `base` of a create ready in the checkout
    /// (repositories-branches-and-worktrees). A branch that the checkout has
    /// stays as it is. One that only `remote` has starts at its tip there. An
    /// absent one starts at the tip of `repository_base`, and is pushed to
    /// `remote` where `push` is set. A failure leaves no new local branch.
    pub(crate) async fn take_base(
        &self,
        repo: &Path,
        base: &str,
        repository_base: &str,
        remote: &str,
        push: bool,
    ) -> Result<NamedBase> {
        let common = std::fs::canonicalize(self.common_dir(repo).await?)?;
        let mut named = NamedBase {
            repo: repo.to_path_buf(),
            branch: base.to_string(),
            made_at: None,
            _lock: NAMED_BASES.lock(common).await,
        };
        if self.has_base(repo, base, repository_base).await? {
            return Ok(named);
        }
        let has_remote = self
            .git(repo, &["remote", "get-url", "--end-of-options", remote])
            .await
            .is_ok();
        let on_remote = has_remote
            && self
                .remote_branch_tip(repo, remote, base)
                .await
                .with_context(|| format!("cannot look for it on the remote {remote}"))?
                .is_some();
        let start = if on_remote {
            self.fetch_task_base(repo, remote, base).await?
        } else if self.branch_exists(repo, repository_base).await? {
            self.branch_tip(repo, repository_base).await?
        } else {
            bail!("{repository_base} has no commit to make it from");
        };
        let args = ["branch", "--no-track", "--end-of-options", base, &start];
        self.git(repo, &args).await?;
        named.made_at = Some(start);
        if push && !on_remote {
            let refspec = format!("refs/heads/{base}:refs/heads/{base}");
            let pushed = self
                .git(repo, &["push", "--end-of-options", remote, &refspec])
                .await;
            if let Err(error) = pushed {
                self.drop_base(named).await;
                return Err(error.context(format!("cannot push it to {remote}")));
            }
        }
        Ok(named)
    }

    /// Take back the branch that [`take_base`](Self::take_base) made, for a
    /// create that is refused. A branch that has moved since stays.
    pub(crate) async fn drop_base(&self, named: NamedBase) {
        let Some(made_at) = &named.made_at else {
            return;
        };
        let reference = format!("refs/heads/{}", named.branch);
        let args = ["update-ref", "-d", "--end-of-options", &reference, made_at];
        if let Err(error) = self.git(&named.repo, &args).await {
            tracing::warn!(branch = %named.branch, "a refused create left its branch: {error:#}");
        }
    }

    /// The commit `branch` points at, as a full sha.
    pub(crate) async fn branch_tip(&self, repo: &Path, branch: &str) -> Result<String> {
        self.git(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &format!("refs/heads/{branch}"),
            ],
        )
        .await
    }

    /// The commit a checkout holds, as a full sha: what a review round
    /// inspected (reviewing-a-request).
    pub(crate) async fn checkout_head(&self, repo: &Path) -> Result<String> {
        self.git(repo, &["rev-parse", "--verify", "HEAD^{commit}"])
            .await
    }

    /// Where the repository keeps the refs every one of its worktrees shares.
    ///
    /// `<repo>/.git` for an ordinary checkout, but a repository registered at
    /// a linked worktree or a bare clone keeps them elsewhere, and only git
    /// knows where — which matters to whoever watches a branch, since a task
    /// branch is written there whichever tree commits to it.
    pub(crate) async fn common_dir(&self, repo: &Path) -> Result<PathBuf> {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        Ok(PathBuf::from(self.git(repo, &args).await?))
    }

    /// Ensure `path` is an existing git work tree.
    pub(crate) async fn validate_repo(&self, path: &Path) -> Result<()> {
        if !path.is_dir() {
            bail!(
                "repo path does not exist or is not a directory: {}",
                path.display()
            );
        }
        let inside = self
            .git(path, &["rev-parse", "--is-inside-work-tree"])
            .await?;
        if inside != "true" {
            bail!("not a git work tree: {}", path.display());
        }
        Ok(())
    }

    /// Current branch of the repo (used as default base branch).
    pub(crate) async fn current_branch(&self, repo: &Path) -> Result<String> {
        self.git(repo, &["symbolic-ref", "--short", "HEAD"])
            .await
            .with_context(|| {
                format!(
                    "cannot resolve current branch of {} (detached HEAD?)",
                    repo.display()
                )
            })
    }

    /// Whether `reference` names a commit the repository holds: the head of
    /// a request under review, before it is fetched (reviewing-a-request). A
    /// reference git cannot read as one is `false`.
    pub(crate) async fn has_commit(&self, repo: &Path, reference: &str) -> Result<bool> {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
            .arg(format!("{reference}^{{commit}}"))
            .output()
            .await
            .context("git could not start")?;
        Ok(output.status.success())
    }

    /// Fetch `branch` from `from` — a remote name or a clone URL — into
    /// `FETCH_HEAD` alone: the head of a request the user reviews, which may
    /// share its name with a branch of the checkout (reviewing-a-request).
    ///
    /// `branch` is a forge's own report of a pull request's head or base
    /// name, checked with `check-ref-format --branch` before it is built
    /// into the refspec below: unchecked, a name holding a colon such as
    /// `good:refs/heads/injected` is not one ref but two, `src:dst`, and
    /// git reads `refs/heads/good:refs/heads/injected` as fetching
    /// `good` into a new local branch `injected` — a ref this call's own
    /// contract, `FETCH_HEAD` alone, never otherwise writes.
    pub(crate) async fn fetch_head_of(&self, repo: &Path, from: &str, branch: &str) -> Result<()> {
        if !self.is_valid_branch_name(repo, branch).await? {
            bail!("not a valid branch name: {branch}");
        }
        self.git(
            repo,
            &[
                "fetch",
                "--end-of-options",
                from,
                &format!("refs/heads/{branch}"),
            ],
        )
        .await?;
        Ok(())
    }

    /// Fetch the head of request `number` from `remote` into `FETCH_HEAD`
    /// alone. GitHub keeps that ref after the head branch is gone
    /// (reviewing-a-request).
    pub(crate) async fn fetch_pull_head(
        &self,
        repo: &Path,
        remote: &str,
        number: i64,
    ) -> Result<()> {
        let head = format!("refs/pull/{number}/head");
        self.git(repo, &["fetch", "--end-of-options", remote, &head])
            .await?;
        Ok(())
    }

    /// Fetch `branch` from `from` into its remote-tracking ref: the base a
    /// merge column verifies before it completes (workflows).
    pub(crate) async fn fetch_branch(&self, repo: &Path, from: &str, branch: &str) -> Result<()> {
        if !self.is_valid_branch_name(repo, branch).await? {
            bail!("not a valid branch name: {branch}");
        }
        self.git(repo, &["fetch", "--end-of-options", from, branch])
            .await?;
        Ok(())
    }

    /// The tip `branch` has on `from` — a remote name or a clone URL — as a
    /// full sha, fetched into `FETCH_HEAD` alone: the base a request merged
    /// into, which the checkout's own branch may not have caught up with
    /// (workflows).
    pub(crate) async fn fetched_tip(
        &self,
        repo: &Path,
        from: &str,
        branch: &str,
    ) -> Result<String> {
        self.fetch_head_of(repo, from, branch).await?;
        self.git(repo, &["rev-parse", "--verify", "FETCH_HEAD^{commit}"])
            .await
    }

    /// Move the local `branch` forward to `to`, a commit already in the
    /// repository, and only forward (workflows): a branch that already holds
    /// `to` is left as it is, one with commits `to` lacks is refused, and a
    /// missing one is created at `to`. Where a worktree has the branch checked
    /// out, `git merge --ff-only` runs in it, which refuses to overwrite a
    /// local change; elsewhere the ref is moved with `update-ref`, guarded by
    /// its old value.
    pub(crate) async fn fast_forward(&self, repo: &Path, branch: &str, to: &str) -> Result<()> {
        if !self.branch_exists(repo, branch).await? {
            // No local branch yet: it starts where the remote's is.
            self.git(
                repo,
                &[
                    "update-ref",
                    "--end-of-options",
                    &format!("refs/heads/{branch}"),
                    to,
                ],
            )
            .await?;
            return Ok(());
        }
        let tip = self.branch_tip(repo, branch).await?;
        if self.is_ancestor(repo, to, &tip).await? {
            return Ok(());
        }
        if !self.is_ancestor(repo, &tip, to).await? {
            bail!("{branch} has commits that {to} lacks: it cannot be fast-forwarded");
        }
        match self.worktree_on(repo, branch).await? {
            Some(worktree) => {
                self.git(
                    &worktree,
                    &["merge", "--ff-only", "--quiet", "--end-of-options", to],
                )
                .await?;
            }
            None => {
                self.git(
                    repo,
                    &[
                        "update-ref",
                        "--end-of-options",
                        &format!("refs/heads/{branch}"),
                        to,
                        &tip,
                    ],
                )
                .await?;
            }
        }
        Ok(())
    }

    /// The diff of `head` from the commit `since`:
    /// `git diff <since>..<head>` (reviewing-a-request).
    pub(crate) async fn diff_since(
        &self,
        worktree: &Path,
        since: &str,
        head: &str,
        view: DiffView<'_>,
    ) -> Result<String> {
        let range = format!("{since}..{head}");
        self.view_diff(worktree, &[&range], view).await
    }

    /// The worktree that has the local `branch` checked out, if one has.
    pub(crate) async fn worktree_on(&self, repo: &Path, branch: &str) -> Result<Option<PathBuf>> {
        let listed = self.git(repo, &["worktree", "list", "--porcelain"]).await?;
        let wanted = format!("branch refs/heads/{branch}");
        let mut path = None;
        for line in listed.lines() {
            if let Some(at) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(at));
            } else if line == wanted {
                return Ok(path);
            }
        }
        Ok(None)
    }

    /// Bring `remote`'s `branch` into the local one, which `worktree` has
    /// checked out: a fast-forward where one is possible, else a merge commit
    /// (hosts, "Squash of a far subtask in the worktree of its parent"). The
    /// caller fetched the remote branch. An uncommitted change to a file that
    /// the merge does not touch stays. Answers the paths that block the merge,
    /// none where the local branch holds the remote one: a blocked merge leaves
    /// the branch and the files as they were.
    pub(crate) async fn take_remote_branch(
        &self,
        worktree: &Path,
        remote: &str,
        branch: &str,
    ) -> Result<Vec<String>> {
        let theirs = format!("refs/remotes/{remote}/{branch}");
        if self.is_ancestor(worktree, &theirs, "HEAD").await? {
            return Ok(Vec::new());
        }
        // A merge that an agent left open is its work: nothing ends it here.
        if self
            .git(
                worktree,
                &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"],
            )
            .await
            .is_ok()
        {
            bail!("a merge is open in {}", worktree.display());
        }
        let merged = self
            .git(
                worktree,
                &["merge", "--no-edit", "--quiet", "--end-of-options", &theirs],
            )
            .await;
        let Err(error) = merged else {
            return Ok(Vec::new());
        };
        let listed = async |args: &[&str]| -> Result<Vec<String>> {
            Ok(paths(&self.git_bytes(worktree, args).await?))
        };
        let conflicts = listed(&["diff", "--name-only", "--diff-filter=U", "-z"]).await?;
        if !conflicts.is_empty() {
            self.git(worktree, &["merge", "--abort"]).await?;
            return Ok(conflicts);
        }
        // Git did not start the merge: it would write over a change that no
        // commit has, or the index holds one.
        let changed = listed(&["diff", "--name-only", "-z", &format!("HEAD...{theirs}")]).await?;
        let staged = listed(&["diff", "--cached", "--name-only", "-z"]).await?;
        let mut open = listed(&["diff", "--name-only", "-z"]).await?;
        open.extend(listed(&["ls-files", "--others", "--exclude-standard", "-z"]).await?);
        open.extend(staged.iter().cloned());
        open.sort();
        open.dedup();
        open.retain(|path| changed.contains(path));
        if open.is_empty() {
            open = staged;
        }
        if open.is_empty() {
            return Err(error);
        }
        Ok(open)
    }

    /// Merge `branch` into the branch `worktree` has checked out, with a
    /// merge and never a rebase, so no published commit is rewritten
    /// (repositories-branches-and-worktrees). `None` is a clean merge. A merge
    /// that stops on a conflict is aborted, and comes back with the paths it
    /// conflicted on.
    ///
    /// A merge that an agent left open in `worktree` is never touched: what
    /// it resolved so far is its work. `branch` then comes back unmerged,
    /// with the paths that it would conflict on.
    pub(crate) async fn merge_branch(
        &self,
        worktree: &Path,
        branch: &str,
    ) -> Result<Option<MergeConflict>> {
        let reference = format!("refs/heads/{branch}");
        let commit = self
            .git(
                worktree,
                &["rev-parse", "--verify", "--end-of-options", &reference],
            )
            .await?;
        let conflict = |files| {
            Ok(Some(MergeConflict {
                branch: branch.to_string(),
                commit: commit.clone(),
                files,
            }))
        };
        let merging = self
            .git(
                worktree,
                &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"],
            )
            .await
            .is_ok();
        if merging {
            if self.is_ancestor(worktree, &commit, "HEAD").await? {
                return Ok(None);
            }
            return conflict(self.conflicting_paths(worktree, &commit).await?);
        }
        let merged = self
            .git(
                worktree,
                &[
                    "merge",
                    "--no-edit",
                    "--quiet",
                    "--end-of-options",
                    &reference,
                ],
            )
            .await;
        let Err(error) = merged else {
            return Ok(None);
        };
        let files = paths(
            &self
                .git_bytes(worktree, &["diff", "--name-only", "--diff-filter=U", "-z"])
                .await?,
        );
        if !files.is_empty() {
            self.git(worktree, &["merge", "--abort"]).await?;
            return conflict(files);
        }
        // Git refuses a merge over uncommitted edits before it looks for a
        // conflict: a retried task can hold both.
        let files = self
            .conflicting_paths(worktree, &commit)
            .await
            .unwrap_or_default();
        if files.is_empty() {
            return Err(error);
        }
        conflict(files)
    }

    /// The paths that a merge of `commit` into HEAD conflicts on, read with no
    /// change to the worktree.
    async fn conflicting_paths(&self, worktree: &Path, commit: &str) -> Result<Vec<String>> {
        let output = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args([
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                "-z",
                "HEAD",
                commit,
            ])
            .output()
            .await
            .context("running git merge-tree")?;
        match output.status.code() {
            Some(0) => Ok(Vec::new()),
            // The first entry is the tree that the merge makes.
            Some(1) => Ok(paths(&output.stdout).into_iter().skip(1).collect()),
            _ => bail!(
                "git merge-tree failed in {}: {}",
                worktree.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        }
    }

    pub async fn delete_branch(&self, repo: &Path, branch: &str) -> Result<()> {
        self.git(repo, &["branch", "-D", "--end-of-options", branch])
            .await?;
        Ok(())
    }

    /// Whether `branch`'s local tip is also what `remote` has for it, read
    /// with `git ls-remote` rather than a fetch: the push check before the
    /// daemon opens a request, and the merge verification before it accepts
    /// `complete_step` for one.
    pub async fn remote_has_branch_tip(
        &self,
        repo: &Path,
        remote: &str,
        branch: &str,
    ) -> Result<bool> {
        let local = self
            .git(repo, &["rev-parse", "--verify", "--end-of-options", branch])
            .await?;
        let refs = self
            .git(
                repo,
                &["ls-remote", "--heads", "--end-of-options", remote, branch],
            )
            .await?;
        Ok(refs
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().next())
            .is_some_and(|sha| sha == local))
    }

    /// Push the local `branch` to `remote` under its own name. It pushes what
    /// the local branch holds, and no other commit.
    pub(crate) async fn push_branch(&self, repo: &Path, remote: &str, branch: &str) -> Result<()> {
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        self.git(repo, &["push", "--end-of-options", remote, &refspec])
            .await?;
        Ok(())
    }

    /// The tip `remote` has for `branch`, read with `git ls-remote` rather
    /// than a fetch, None where the remote carries no such branch: one
    /// deleted after the request it served merged
    /// (babysitting-a-request-by-hand).
    pub(crate) async fn remote_branch_tip(
        &self,
        repo: &Path,
        remote: &str,
        branch: &str,
    ) -> Result<Option<String>> {
        let reference = format!("refs/heads/{branch}");
        let refs = self
            .git(
                repo,
                &[
                    "ls-remote",
                    "--heads",
                    "--end-of-options",
                    remote,
                    &reference,
                ],
            )
            .await?;
        // Git matches the end of a ref name, so each line names its own.
        Ok(refs
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, name)| *name == reference)
            .map(|(sha, _)| sha.to_string()))
    }

    /// Whether `worktree` holds no uncommitted change: a keeper's own
    /// worktree, read before teardown decides its work is safe to discard
    /// (babysitting-a-request-by-hand).
    pub(crate) async fn is_clean(&self, worktree: &Path) -> Result<bool> {
        let status = self.git(worktree, &["status", "--porcelain"]).await?;
        Ok(status.trim().is_empty())
    }

    /// True when `ancestor` is reachable from `descendant` — the merge
    /// verification used before accepting a merge column's `complete_step`.
    pub async fn is_ancestor(&self, repo: &Path, ancestor: &str, descendant: &str) -> Result<bool> {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args([
                "merge-base",
                "--is-ancestor",
                "--end-of-options",
                ancestor,
                descendant,
            ])
            .output()
            .await
            .context("running git merge-base")?;
        Ok(output.status.success())
    }

    /// Diff of the task branch against its merge base with `base`
    /// (`git diff base...branch`).
    ///
    /// There is no merge base when the repository had no commits as the task
    /// started: the base branch was unborn and the task branch was cut orphan
    /// from it. Then the whole branch is the change, and the empty tree is
    /// what it is read against.
    pub async fn diff(&self, repo: &Path, base: &str, branch: &str) -> Result<String> {
        self.diff_view(repo, base, branch, DiffView::default())
            .await
    }

    /// [`diff`](Self::diff), narrowed by `view`.
    pub(crate) async fn diff_view(
        &self,
        repo: &Path,
        base: &str,
        branch: &str,
        view: DiffView<'_>,
    ) -> Result<String> {
        let revs = self.change_revs(repo, base, branch).await;
        let revs: Vec<&str> = revs.iter().map(String::as_str).collect();
        self.view_diff(repo, &revs, view).await
    }

    /// What `commit` is read against to show what it brought into the branch
    /// it landed on: its first parent. For a task's merge commit the diff of
    /// the two is the task's whole change as merged; this holds for a
    /// fast-forward (single-parent) commit too.
    ///
    /// A root commit has no first parent, and `{commit}^1` names nothing at
    /// all there — git refuses the revision rather than reading it as empty.
    /// It is reachable: a repository with no commits is one Ariadne works in
    /// (repositories-branches-and-worktrees), and the first task to land in one
    /// lands the commit the whole repository starts from. So the empty tree
    /// stands in, the same way it does for the orphan branch that commit was
    /// written on ([`diff`](Self::diff)) — without it the diff of that task is
    /// a 409 for as long as the task exists, and after the cleanup there is
    /// nothing else left to read.
    pub async fn first_parent(&self, repo: &Path, commit: &str) -> String {
        let parent = format!("{commit}^1");
        // `--verify --quiet` answers the question and prints nothing when the
        // answer is no: a root commit is not an error to report, it is the
        // other branch of this method.
        let args = ["rev-parse", "--verify", "--quiet", "--end-of-options"];
        match self.git(repo, &[&args[..], &[&parent]].concat()).await {
            Ok(_) => parent,
            Err(_) => EMPTY_TREE.to_string(),
        }
    }
}

/// The records of `git ls-tree -z`: `<mode> <type> <id>\t<path>`.
fn parse_tree(listing: &[u8]) -> Vec<TreeFile> {
    listing
        .split(|byte| *byte == 0)
        .filter_map(|record| {
            let tab = record.iter().position(|byte| *byte == b'\t')?;
            let header = std::str::from_utf8(&record[..tab]).ok()?;
            let mut parts = header.split(' ');
            let mode = parts.next()?.to_string();
            let oid = parts.nth(1)?.to_string();
            Some(TreeFile {
                mode,
                oid,
                path: path_name(&record[tab + 1..]),
            })
        })
        .collect()
}

/// Whether `branch` is a plain branch name: letters, digits, `-`, `_`, `.`
/// and `/`, with no part that starts with `-` or `.`, no `..` and no `.lock`
/// end. A branch that a source names for a moved task is one (hosts).
pub(crate) fn plain_branch_name(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 255
        && branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
        && !branch.contains("..")
        && !branch.ends_with(".lock")
        && !branch.ends_with('/')
        && branch
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with(['-', '.']))
}

/// The worktrees with `branch` checked out, of the output of
/// `git worktree list --porcelain`: one block for each worktree, the main
/// checkout first.
fn worktrees_on_branch(listed: &str, branch: &str) -> Vec<PathBuf> {
    let wanted = format!("branch refs/heads/{branch}");
    listed
        .split("\n\n")
        .filter(|block| block.lines().any(|line| line == wanted))
        .filter_map(|block| {
            block
                .lines()
                .find_map(|line| line.strip_prefix("worktree "))
        })
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The main checkout and a linked worktree on the branch are named: not a
    /// detached one, and not one on a branch whose name only starts the same.
    #[test]
    fn the_worktrees_on_a_branch_are_the_ones_that_have_it_checked_out() {
        let listed = "worktree /repo\nHEAD 1\nbranch refs/heads/task\n\n\
                      worktree /trees/a\nHEAD 2\nbranch refs/heads/task\n\n\
                      worktree /trees/b\nHEAD 3\ndetached\n\n\
                      worktree /trees/c\nHEAD 4\nbranch refs/heads/task-2\n";
        assert_eq!(
            worktrees_on_branch(listed, "task"),
            [PathBuf::from("/repo"), PathBuf::from("/trees/a")]
        );
    }

    fn init_repo(dir: &Path) {
        for args in [
            vec!["init", "-q"],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "--allow-empty",
                "-q",
                "-m",
                "init",
            ],
        ] {
            assert!(
                std::process::Command::new("git")
                    .args(args)
                    .current_dir(dir)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }

    /// A `worktree_root` of `--force` turns a task's worktree path into
    /// `--force/pr-example`: without an options terminator before the path,
    /// `git worktree add` would read it as an unrecognized flag rather than
    /// the directory to create. The path is data at every call that takes
    /// one, not only here.
    ///
    /// The path must be relative, and it must be the git argument itself
    /// that starts with `-`: `repo.path().join("--force")` is absolute, so
    /// it never starts with `-` and would pass even the unguarded call this
    /// test is written to catch. Resolved against `repo` by git's own
    /// `-C`, a relative `--force/pr-example` is what `worktree_root`
    /// actually hands `add_worktree` once joined onto a task's own
    /// branch-named tail.
    #[tokio::test]
    async fn concurrent_worktree_registrations_share_the_repository_lock() {
        let repo = tempfile::tempdir().unwrap();
        init_repo(repo.path());
        let base = GitManager.current_branch(repo.path()).await.unwrap();
        let trees: Vec<_> = (0..8)
            .map(|i| (repo.path().join(format!("tree-{i}")), format!("branch-{i}")))
            .collect();
        futures_util::future::join_all(trees.iter().map(|(path, branch)| async {
            GitManager
                .add_worktree(repo.path(), path, branch, &base)
                .await
                .unwrap();
            assert!(path.join(".git").is_file());
            GitManager.remove_worktree(repo.path(), path).await.unwrap();
        }))
        .await;
        assert!(trees.iter().all(|(path, _)| !path.exists()));
    }

    fn git_out(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    /// A checkout whose `origin` is a bare copy of it, and the local branch
    /// `task` one commit past the base, as an earlier run left it.
    fn moved_checkout() -> (tempfile::TempDir, std::path::PathBuf, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        init_repo(&repo);
        let base = git_out(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
        let bare = dir.path().join("origin.git");
        git_out(dir.path(), &["clone", "-q", "--bare", "repo", "origin.git"]);
        git_out(
            &repo,
            &["remote", "add", "origin", &bare.display().to_string()],
        );
        git_out(&repo, &["branch", "task"]);
        git_out(&repo, &["checkout", "-q", "task"]);
        git_out(
            &repo,
            &["commit", "--allow-empty", "-q", "-m", "earlier run"],
        );
        git_out(&repo, &["checkout", "-q", &base]);
        (dir, repo, base)
    }

    /// A source names the branch of a moved task; the worker takes only a
    /// plain branch name, never an option or a path out of `refs/heads`.
    #[test]
    fn a_moved_branch_must_be_a_plain_branch_name() {
        for good in ["fix-it-r9jr7c", "feature/x.y", "a_b"] {
            assert!(plain_branch_name(good), "{good}");
        }
        for bad in [
            "", "-x", "a/../b", "a/.b", "a b", "x.lock", "a/", "a//b", "a:b",
        ] {
            assert!(!plain_branch_name(bad), "{bad:?}");
        }
    }

    /// A moved task's branch starts at what the forge holds of it, not at
    /// what an earlier run on this host left (hosts).
    #[tokio::test]
    async fn a_moved_branch_restarts_at_its_pushed_tip() {
        let (_dir, repo, base) = moved_checkout();
        // The other host pushed the branch at the base plus its own commit.
        git_out(&repo, &["branch", "pushed", &base]);
        git_out(&repo, &["checkout", "-q", "pushed"]);
        git_out(
            &repo,
            &["commit", "--allow-empty", "-q", "-m", "other host"],
        );
        let pushed = git_out(&repo, &["rev-parse", "HEAD"]);
        git_out(&repo, &["push", "-q", "origin", "pushed:task"]);
        git_out(&repo, &["checkout", "-q", &base]);

        GitManager
            .restart_branch(&repo, "task", "origin")
            .await
            .unwrap();

        assert_eq!(git_out(&repo, &["rev-parse", "task"]), pushed);
    }

    /// A branch the forge does not hold goes, so the next worktree cuts it
    /// from the base branch (hosts).
    #[tokio::test]
    async fn a_moved_branch_that_was_never_pushed_restarts_from_the_base() {
        let (_dir, repo, base) = moved_checkout();

        GitManager
            .restart_branch(&repo, "task", "origin")
            .await
            .unwrap();
        assert!(!GitManager.branch_exists(&repo, "task").await.unwrap());
        let tree = repo.parent().unwrap().join("tree");
        GitManager
            .add_worktree(&repo, &tree, "task", &base)
            .await
            .unwrap();

        assert_eq!(
            git_out(&repo, &["rev-parse", "task"]),
            git_out(&repo, &["rev-parse", &base])
        );
    }

    #[tokio::test]
    async fn a_worktree_path_that_looks_like_a_flag_is_still_created() {
        let repo = tempfile::tempdir().unwrap();
        init_repo(repo.path());
        let git = GitManager;
        let base = git.current_branch(repo.path()).await.unwrap();
        let relative = Path::new("--force/pr-example");
        let created = repo.path().join(relative);

        git.add_worktree(repo.path(), relative, "feature", &base)
            .await
            .unwrap();
        assert!(created.join(".git").exists(), "{}", created.display());

        git.remove_worktree(repo.path(), relative).await.unwrap();
        assert!(!created.exists());
    }

    /// The same path shape reaches a detached worktree the same way
    /// (reviewing-a-request). `checkout_detached` and the closing
    /// `remove_worktree` take the real path once the worktree exists — `-C`'s
    /// own argument is already safe regardless of a leading `-`, since a
    /// required-argument flag consumes whatever follows it as data — so only
    /// `add_detached_worktree`'s own path is what this test is written to
    /// catch, the same way as above.
    #[tokio::test]
    async fn a_detached_worktree_path_that_looks_like_a_flag_is_still_created() {
        let repo = tempfile::tempdir().unwrap();
        init_repo(repo.path());
        let git = GitManager;
        let base = git.current_branch(repo.path()).await.unwrap();
        let relative = Path::new("--detach/review");
        let created = repo.path().join(relative);

        git.add_detached_worktree(repo.path(), relative, &base)
            .await
            .unwrap();
        assert!(created.join(".git").exists(), "{}", created.display());

        git.checkout_detached(&created, &base).await.unwrap();
        git.remove_worktree(repo.path(), relative).await.unwrap();
        assert!(!created.exists());
    }

    /// A forge's own report of a pull request's head branch is not a trusted
    /// value: `good:refs/heads/injected` is not one branch name but a
    /// `src:dst` refspec, and unvalidated, `fetch_head_of`'s own
    /// `refs/heads/{branch}` would hand git exactly that — fetching `good`
    /// from the remote into a brand new local branch `injected`, despite
    /// this call's contract of writing `FETCH_HEAD` alone. Checked with
    /// `check-ref-format --branch` first, the colon refuses the whole name
    /// before it ever reaches the fetch, and no local ref is created.
    #[tokio::test]
    async fn fetch_head_of_refuses_a_branch_name_that_is_really_a_refspec() {
        let from = tempfile::tempdir().unwrap();
        init_repo(from.path());
        assert!(
            std::process::Command::new("git")
                .args(["branch", "good"])
                .current_dir(from.path())
                .status()
                .unwrap()
                .success()
        );

        let repo = tempfile::tempdir().unwrap();
        init_repo(repo.path());
        let git = GitManager;
        let from_path = from.path().display().to_string();

        let result = git
            .fetch_head_of(repo.path(), &from_path, "good:refs/heads/injected")
            .await;
        assert!(result.is_err(), "{result:?}");

        assert!(
            !git.branch_exists(repo.path(), "injected").await.unwrap(),
            "a branch name holding a colon must never create a local ref"
        );
    }

    fn git_in(dir: &Path, args: &[&str]) {
        assert!(
            std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(dir)
                .status()
                .unwrap()
                .success()
        );
    }

    /// A path filter is a literal file name, keeps a rename a rename, and
    /// `--stat` names each file in full (reviewing-a-request).
    #[tokio::test]
    async fn a_path_filter_is_literal_keeps_renames_and_stat_names_are_full() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        init_repo(dir);
        let long = "some_very_long_directory_name_that_is_common_to_multiple_source_files/one";
        std::fs::create_dir_all(dir.join(long)).unwrap();
        let long_file = format!("{long}/some_very_long_source_filename.txt");
        for (name, text) in [("a[1].txt", "x\n"), ("a1.txt", "y\n"), ("old.txt", "z\n")] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        std::fs::write(dir.join(&long_file), "l\n").unwrap();
        git_in(dir, &["add", "."]);
        git_in(dir, &["commit", "-q", "-m", "one"]);
        git_in(dir, &["mv", "old.txt", "new.txt"]);
        std::fs::write(dir.join("a[1].txt"), "x2\n").unwrap();
        std::fs::write(dir.join("a1.txt"), "y2\n").unwrap();
        std::fs::write(dir.join(&long_file), "l2\n").unwrap();
        git_in(dir, &["add", "."]);
        git_in(dir, &["commit", "-q", "-m", "two"]);
        let git = GitManager;
        let view = |stat, path: Option<&'static str>| DiffView {
            stat,
            path: path.map(str::as_bytes),
            quoted: false,
        };

        let literal = git
            .diff_since(dir, "HEAD~1", "HEAD", view(true, Some("a[1].txt")))
            .await
            .unwrap();
        assert!(literal.contains("a[1].txt") && !literal.contains("a1.txt"));

        let renamed = git
            .diff_since(dir, "HEAD~1", "HEAD", view(false, Some("new.txt")))
            .await
            .unwrap();
        assert!(renamed.contains("rename from old.txt"), "{renamed}");
        let dotted = git
            .diff_since(dir, "HEAD~1", "HEAD", view(false, Some("./new.txt")))
            .await
            .unwrap();
        assert_eq!(dotted, renamed);

        let stat = git
            .diff_since(dir, "HEAD~1", "HEAD", view(true, None))
            .await
            .unwrap();
        assert!(stat.contains(&long_file), "{stat}");
        assert!(stat.contains("old.txt => new.txt"), "{stat}");
    }
}
