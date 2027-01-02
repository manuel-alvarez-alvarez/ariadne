//! The three reads of a task's change: its diff, the tree at its head and one
//! file of that head, before the merge and after it
//! (http-api-event-stream-and-usage).

use std::path::PathBuf;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{Harness, get, harness, sh, test_pin};
use ariadne_core::{Actor, TaskStatus};
use ariadne_store::Task;

const COMMIT: &str = "git -c user.email=t@t -c user.name=t commit -qm";

struct Browsed {
    h: Harness,
    repo: PathBuf,
    task: Task,
}

impl Browsed {
    /// A task whose branch is not cut yet, on a repository whose `main` holds
    /// `file.txt`, `keep.txt`, `gone.txt` and `old.txt`.
    async fn unstarted() -> Self {
        let h = harness().await;
        let path = h.git_repo("repo");
        sh(
            &path,
            &format!(
                "printf 'keep\\n' > keep.txt && printf 'gone\\n' > gone.txt && \
                 printf 'one\\ntwo\\nthree\\nfour\\n' > old.txt && git add . && {COMMIT} base"
            ),
        );
        let repo = h.repository(&path).await;
        let parent = h.parent_on(&repo, test_pin()).await;
        let task = h.task_on(&parent, &repo, "Browse", test_pin()).await;
        Self {
            h,
            repo: path,
            task,
        }
    }

    /// The same with its branch cut: one file modified, one added, one
    /// deleted, one renamed, a symlink and a submodule added. The checkout
    /// stays on `main`.
    async fn started() -> Self {
        let browsed = Self::unstarted().await;
        sh(
            &browsed.repo,
            &format!(
                "git checkout -qb {branch} && printf 'changed\\n' > file.txt && \
                 mkdir sub && printf 'new\\n' > sub/added.txt && git rm -q gone.txt && \
                 git mv old.txt new.txt && ln -s keep.txt link && git add . && \
                 git update-index --add --cacheinfo 160000,$(git rev-parse HEAD),module && \
                 {COMMIT} work && git checkout -qf main",
                branch = browsed.task.branch
            ),
        );
        browsed
    }

    fn uri(&self, rest: &str) -> String {
        format!("/v1/tasks/{}/{rest}", self.task.id)
    }

    fn rev(&self, rev: &str) -> String {
        sh(&self.repo, &format!("git rev-parse {rev}"))
    }

    async fn text(&self, rest: &str) -> String {
        let (status, body) = self.h.send(get(&self.uri(rest))).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        String::from_utf8(body).unwrap()
    }

    async fn read(&self, rest: &str) -> Value {
        self.h.get(&self.uri(rest)).await
    }

    /// Commit `files` on the task branch, by the shell that writes them.
    fn commit_on_branch(&self, write: &str) {
        sh(
            &self.repo,
            &format!(
                "git checkout -q {} && {write} && git add . && {COMMIT} more && git checkout -q main",
                self.task.branch
            ),
        );
    }

    /// Land the branch on `main` as one squashed commit, record it as the
    /// task's merge commit and remove the branch.
    async fn land(&self) -> String {
        sh(
            &self.repo,
            &format!(
                "git merge -q --squash {branch} && {COMMIT} landed && git branch -qD {branch}",
                branch = self.task.branch
            ),
        );
        let merge = self.rev("main");
        self.h.advance(&self.task, TaskStatus::InProgress).await;
        self.h
            .store
            .transition_task(
                &self.task.id,
                TaskStatus::Finished,
                Actor::Daemon,
                None,
                Some(&merge),
            )
            .await
            .unwrap();
        merge
    }
}

fn entry(path: &str, kind: &str, change: Option<&str>, from: Option<&str>) -> Value {
    json!({"path": path, "kind": kind, "change": change, "from_path": from})
}

fn changed_tree() -> Value {
    json!([
        entry("file.txt", "file", Some("modified"), None),
        entry("gone.txt", "file", Some("deleted"), None),
        entry("keep.txt", "file", None, None),
        entry("link", "symlink", Some("added"), None),
        entry("module", "submodule", Some("added"), None),
        entry("new.txt", "file", Some("renamed"), Some("old.txt")),
        entry("sub/added.txt", "file", Some("added"), None),
    ])
}

#[tokio::test]
async fn the_tree_lists_each_file_at_the_head_and_each_file_deleted_since_the_base() {
    let t = Browsed::started().await;
    let tree = t.read("tree").await;
    assert_eq!(tree["head_sha"], t.rev(&t.task.branch));
    assert_eq!(tree["base_sha"], t.rev("main"));
    assert_eq!(tree["entries"], changed_tree());
}

/// The base moved after the branch was cut: `base_sha` is where they part, so
/// what landed on `main` since is no change of the task.
#[tokio::test]
async fn the_tree_compares_the_head_with_the_merge_base() {
    let t = Browsed::started().await;
    let fork = t.rev("main");
    sh(
        &t.repo,
        &format!("echo other > other.txt && git add other.txt && {COMMIT} other"),
    );
    let tree = t.read("tree").await;
    assert_eq!(tree["base_sha"], fork);
    assert_eq!(tree["entries"], changed_tree());
}

#[tokio::test]
async fn a_merged_task_reads_its_merge_commit_against_its_first_parent() {
    let t = Browsed::started().await;
    let parent = t.rev("main");
    let merge = t.land().await;
    // A later commit on the base is no part of the merged change.
    sh(
        &t.repo,
        &format!("echo later > keep.txt && git add . && {COMMIT} later"),
    );

    let tree = t.read("tree").await;
    assert_eq!(tree["head_sha"], merge);
    assert_eq!(tree["base_sha"], parent);
    assert_eq!(tree["entries"], changed_tree());

    let file = t.read("files?path=keep.txt").await;
    assert_eq!(file["head_sha"], merge);
    assert_eq!(file["text"], "keep\n");

    let stat = t.text("diff?stat=true").await;
    assert!(stat.contains("sub/added.txt "), "{stat}");
    assert!(!stat.contains("keep.txt "), "{stat}");
    let one = t.text("diff?path=file.txt").await;
    assert!(one.contains("+changed"), "{one}");
    assert!(!one.contains("added.txt"), "{one}");
}

#[tokio::test]
async fn a_file_is_read_at_the_head_and_never_from_the_working_tree() {
    let t = Browsed::started().await;
    std::fs::write(t.repo.join("keep.txt"), "uncommitted\n").unwrap();
    let file = t.read("files?path=file.txt").await;
    assert_eq!(
        file,
        json!({"path": "file.txt", "head_sha": t.rev(&t.task.branch), "size": 8,
               "binary": false, "truncated": false, "text": "changed\n"})
    );
    assert_eq!(t.read("files?path=keep.txt").await["text"], "keep\n");
    assert_eq!(
        t.read("files?path=./sub//added.txt").await["path"],
        "sub/added.txt"
    );
    // A symlink is its target, not the file it points at.
    assert_eq!(t.read("files?path=link").await["text"], "keep.txt");
}

#[tokio::test]
async fn a_large_or_binary_file_answers_no_text() {
    let t = Browsed::started().await;
    t.commit_on_branch(
        "head -c 1048576 /dev/zero | tr '\\0' a > limit.txt && \
         head -c 1048577 /dev/zero | tr '\\0' a > large.txt && \
         head -c 1048577 /dev/zero > large.bin && \
         printf 'a\\0b' > small.bin && \
         { head -c 8000 /dev/zero | tr '\\0' a; printf '\\0'; } > late-nul.txt",
    );
    let flags = |file: &Value| {
        (
            file["size"].as_u64().unwrap(),
            file["binary"].as_bool().unwrap(),
            file["truncated"].as_bool().unwrap(),
            file["text"].is_string(),
        )
    };
    let read = async |path: &str| flags(&t.read(&format!("files?path={path}")).await);
    assert_eq!(read("limit.txt").await, (1048576, false, false, true));
    assert_eq!(read("large.txt").await, (1048577, false, true, false));
    assert_eq!(read("large.bin").await, (1048577, true, true, false));
    assert_eq!(read("small.bin").await, (3, true, false, false));
    assert_eq!(read("late-nul.txt").await, (8001, false, false, true));
}

#[tokio::test]
async fn a_path_that_is_no_file_at_the_head_is_refused() {
    let t = Browsed::started().await;
    for absent in [
        "gone.txt", "old.txt", "sub", "module", "nothing", "-x", "*.txt",
    ] {
        t.h.error(
            get(&t.uri(&format!("files?path={absent}"))),
            StatusCode::NOT_FOUND,
        )
        .await;
    }
    for bad in [
        "files",
        "files?path=",
        "files?path=%20",
        "files?path=/etc/passwd",
        "files?path=a/../b",
        "diff?path=",
        "diff?path=/etc/passwd",
        "diff?path=a/../b",
    ] {
        t.h.error(get(&t.uri(bad)), StatusCode::BAD_REQUEST).await;
    }
}

#[tokio::test]
async fn the_task_diff_takes_a_stat_and_a_path() {
    let t = Browsed::started().await;
    let stat = t.text("diff?stat=true").await;
    assert!(stat.contains("sub/added.txt "), "{stat}");
    assert!(stat.contains("old.txt => new.txt"), "{stat}");
    assert!(!stat.contains("+++ "), "{stat}");
    let one = t.text("diff?path=sub/added.txt").await;
    assert!(one.contains("+++ b/sub/added.txt"), "{one}");
    assert!(!one.contains("+changed"), "{one}");
    let renamed = t.text("diff?path=new.txt").await;
    assert!(renamed.contains("rename from old.txt"), "{renamed}");
}

#[tokio::test]
async fn a_task_with_no_branch_answers_a_conflict() {
    let t = Browsed::unstarted().await;
    for read in ["diff", "tree", "files?path=file.txt"] {
        t.h.error(get(&t.uri(read)), StatusCode::CONFLICT).await;
    }
}

/// A repository with no commit: the branch is orphan, so the whole of it is
/// the change, against the empty tree.
#[tokio::test]
async fn a_task_on_an_unborn_base_reads_its_whole_branch_as_added() {
    let h = harness().await;
    let path = h.at("empty");
    std::fs::create_dir_all(&path).unwrap();
    sh(&path, "git init -q -b main");
    let repo = h.repository(&path).await;
    let parent = h.parent_on(&repo, test_pin()).await;
    let task = h.task_on(&parent, &repo, "First", test_pin()).await;
    sh(
        &path,
        &format!(
            "git checkout -q --orphan {} && echo one > one.txt && git add . && {COMMIT} one",
            task.branch
        ),
    );
    let tree: Value = h.get(&format!("/v1/tasks/{}/tree", task.id)).await;
    assert_eq!(tree["base_sha"], "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
    assert_eq!(
        tree["entries"],
        json!([entry("one.txt", "file", Some("added"), None)])
    );
}

/// Names that are not UTF-8, or that start with a quote, are quoted as Git
/// quotes them: two that differ stay two, and each reads back by that name.
/// The files go into the index directly, as not every filesystem holds them.
#[tokio::test]
async fn a_name_that_is_not_utf8_is_listed_quoted_and_reads_back() {
    let t = Browsed::started().await;
    sh(
        &t.repo,
        &format!(
            "git checkout -q {branch} && \
             one=$(echo one | git hash-object -w --stdin) && \
             two=$(echo two | git hash-object -w --stdin) && \
             {{ printf '100644 %s\tcaf\\351\\0' $one; printf '100644 %s\tcaf\\350\\0' $two; \
                printf '100644 %s\t\"q\"\\0' $one; }} | git update-index -z --index-info && \
             {COMMIT} odd && git checkout -qf main",
            branch = t.task.branch
        ),
    );
    let tree = t.read("tree").await;
    let odd = [r#""\"q\"""#, r#""caf\350""#, r#""caf\351""#];
    for name in odd {
        assert!(
            tree["entries"]
                .as_array()
                .unwrap()
                .contains(&entry(name, "file", Some("added"), None)),
            "{name} in {tree}"
        );
    }
    for (name, text) in odd.into_iter().zip(["one\n", "two\n", "one\n"]) {
        let query = percent(name);
        let file = t.read(&format!("files?path={query}")).await;
        assert_eq!(file["path"], name);
        assert_eq!(file["text"], text);
        let diff = t.text(&format!("diff?path={query}")).await;
        assert_eq!(diff.matches("diff --git").count(), 1, "{name}: {diff}");
        assert!(diff.contains(format!("+{text}").trim_end()), "{diff}");
    }
    // A quoted name is checked as the path it stands for.
    for bad in [
        r#""../x""#,
        r#""/etc/passwd""#,
        r#""""#,
        "a\0b",
        r#""a\000b""#,
    ] {
        for read in ["files", "diff"] {
            let uri = t.uri(&format!("{read}?path={}", percent(bad)));
            t.h.error(get(&uri), StatusCode::BAD_REQUEST).await;
        }
    }
}

/// `text` as the value of a query parameter.
fn percent(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

#[tokio::test]
async fn the_openapi_document_names_the_task_reads() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for path in ["/v1/tasks/{id}/tree", "/v1/tasks/{id}/files"] {
        assert!(doc["paths"][path]["get"].is_object(), "{path}");
    }
    let diff = doc["paths"]["/v1/tasks/{id}/diff"]["get"]["parameters"].to_string();
    assert!(
        diff.contains("\"stat\"") && diff.contains("\"path\""),
        "{diff}"
    );
    for name in ["WorktreeTreeDto", "TreeEntryDto", "FileContentsDto"] {
        assert!(doc["components"]["schemas"][name].is_object(), "{name}");
    }
}
