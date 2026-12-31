//! Normalized forge data, and the one path from a forge read to the row of
//! a request Ariadne starts to work on.
use super::PullRequestRef;
use ariadne_store::{
    ForgeIntegration, NewPullRequest, NewPullRequestComment, PullRequestRow, Store,
};

/// Whether `line` is a trailer a coding agent's skill appends and the forge
/// must never see: `Co-Authored-By:`, a `Generated with` footer — led by an
/// emoji or not, a markdown link in it or not — or a tool's `Signed-off-by:`.
/// A leading run of anything but a letter or a digit is skipped first, so an
/// emoji or other mark before the words does not hide them.
fn is_trailer_line(line: &str) -> bool {
    let trimmed = line
        .trim()
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("co-authored-by:")
        || lower.starts_with("generated with")
        || lower.starts_with("signed-off-by:")
}

/// `text` without the trailer lines a coding agent's skill leaves at its
/// end — `Co-Authored-By`, `Generated with …`, `Signed-off-by` — and the
/// blank lines before them. The rest of the text is unchanged, and text with
/// no trailing trailer is answered whole.
pub(crate) fn strip_trailers(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut cut = lines.len();
    let mut at = lines.len();
    loop {
        let mut before = at;
        while before > 0 && lines[before - 1].trim().is_empty() {
            before -= 1;
        }
        if before == 0 || !is_trailer_line(lines[before - 1]) {
            break;
        }
        at = before - 1;
        cut = at;
    }
    if cut == lines.len() {
        return text.to_string();
    }
    // The blank line that used to separate the real text from the trailer
    // block goes with it, so the text does not keep a footer's empty shell.
    while cut > 0 && lines[cut - 1].trim().is_empty() {
        cut -= 1;
    }
    lines[..cut].join("\n")
}

/// What a detail fetch reads of one request beyond the list fetch's
/// fields (pull-requests): the request as `pull_request` reads it, every
/// comment with its thread, the checks that failed on the head, and whether the
/// head is behind its base.
#[derive(Debug, Clone)]
pub struct ForgeDetails {
    pub pull: ForgePullRequest,
    pub comments: Vec<NewPullRequestComment>,
    pub failed_checks: Vec<FailedCheck>,
    pub behind_base: bool,
}

/// One check that failed on a request's head, as `pull_requests.failed_checks`
/// stores it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FailedCheck {
    pub name: String,
    pub url: String,
    pub conclusion: String,
}

/// One review a reviewer session posts in the name of the integration
/// login (reviewing-a-request): its round body and inline findings.
/// The user gives every forge approval.
#[derive(Debug, Clone)]
pub struct ReviewDraft {
    /// Ask for changes; else the review is a comment.
    pub request_changes: bool,
    /// The head the review is on.
    pub head_sha: String,
    /// The body of this review round.
    pub body: String,
    pub comments: Vec<DraftComment>,
}

/// One inline comment of a [`ReviewDraft`], its body already led by its
/// priority.
#[derive(Debug, Clone)]
pub struct DraftComment {
    pub path: String,
    pub line: i64,
    pub body: String,
}

/// The lines a unified diff shows on its new side, by path
/// (reviewing-a-request): every line of a hunk that is added or kept, numbered
/// as the new file numbers it, and none of the removed ones, which have no
/// number there. A forge takes an inline comment on these lines alone: GitHub
/// refuses any other outright, so a finding is checked here before it goes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ShownLines {
    /// Each path's hunks as `(first, last)` on the new side, inclusive.
    by_path: std::collections::HashMap<String, Vec<(i64, i64)>>,
}

impl ShownLines {
    /// Read `diff`, as `git diff` writes it. A path comes from its `+++ b/`
    /// header, and each `@@ -a,b +c,d @@` hunk shows the new side's lines
    /// `c` through `c + d - 1`; a hunk with no count, `+c`, shows the one
    /// line `c`. A deleted file, `+++ /dev/null`, shows nothing.
    pub(crate) fn parse(diff: &str) -> Self {
        let mut by_path: std::collections::HashMap<String, Vec<(i64, i64)>> =
            std::collections::HashMap::new();
        let mut path: Option<String> = None;
        // The old and new lines a hunk still owes: while it owes any, a line
        // is hunk content, so an added `++ "b/x"` is no file header.
        let (mut old_left, mut new_left) = (0_i64, 0_i64);
        for line in diff.lines() {
            if (old_left > 0 || new_left > 0)
                && !line.starts_with("diff --git ")
                && !line.starts_with("@@ ")
            {
                match line.as_bytes().first() {
                    Some(b'+') => new_left -= 1,
                    Some(b'-') => old_left -= 1,
                    Some(b'\\') => {}
                    _ => {
                        old_left -= 1;
                        new_left -= 1;
                    }
                }
                continue;
            }
            // A deleted or binary file has no `+++` header, so the path its
            // `diff --git` line names is recorded as present, with no line.
            if let Some(to) = line
                .strip_prefix("rename to ")
                .or_else(|| line.strip_prefix("copy to "))
            {
                let named = match to.strip_prefix('"') {
                    Some(quoted) => unquote(quoted),
                    None => to.to_string(),
                };
                by_path.entry(named).or_default();
                continue;
            }
            if let Some(rest) = line.strip_prefix("diff --git ") {
                if let Some(named) = diff_git_path(rest) {
                    by_path.entry(named).or_default();
                }
                continue;
            }
            if let Some(header) = line.strip_prefix("+++ ") {
                let header = match header.strip_prefix('"') {
                    Some(quoted) => unquote(quoted),
                    None => header.split('\t').next().unwrap_or(header).to_string(),
                };
                path = header.strip_prefix("b/").map(str::to_string);
                if let Some(path) = &path {
                    by_path.entry(path.clone()).or_default();
                }
                continue;
            }
            let Some(rest) = line.strip_prefix("@@ ") else {
                continue;
            };
            let Some(current) = path.as_ref() else {
                continue;
            };
            let Some(new_side) = rest.split(' ').find_map(|part| part.strip_prefix('+')) else {
                continue;
            };
            let old_count = rest
                .split(' ')
                .find_map(|part| part.strip_prefix('-'))
                .map(|old| match old.split_once(',') {
                    Some((_, count)) => count.parse::<i64>().unwrap_or(0),
                    None => 1,
                })
                .unwrap_or(0);
            let (start, count) = match new_side.split_once(',') {
                Some((start, count)) => (start.parse::<i64>(), count.parse::<i64>()),
                None => (new_side.parse::<i64>(), Ok(1)),
            };
            let (Ok(start), Ok(count)) = (start, count) else {
                continue;
            };
            old_left = old_count;
            new_left = count.max(0);
            if count < 1 {
                continue;
            }
            by_path
                .entry(current.clone())
                .or_default()
                .push((start, start + count - 1));
        }
        Self { by_path }
    }

    /// The new-side ranges the diff shows of `path`, as `10-14, 41`, sorted
    /// and merged where they touch; `None` where the diff holds no such file,
    /// and an empty string for a file that shows no new-side line.
    pub(crate) fn ranges(&self, path: &str) -> Option<String> {
        let mut hunks = self.by_path.get(path)?.clone();
        hunks.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (first, last) in hunks {
            match merged.last_mut() {
                Some(prev) if first <= prev.1 + 1 => prev.1 = prev.1.max(last),
                _ => merged.push((first, last)),
            }
        }
        Some(
            merged
                .iter()
                .map(|&(first, last)| match first == last {
                    true => first.to_string(),
                    false => format!("{first}-{last}"),
                })
                .collect::<Vec<_>>()
                .join(", "),
        )
    }

    /// Whether the diff shows `line` of `path` on its new side.
    pub(crate) fn shows(&self, path: &str, line: i64) -> bool {
        self.by_path.get(path).is_some_and(|hunks| {
            hunks
                .iter()
                .any(|&(first, last)| (first..=last).contains(&line))
        })
    }
}

/// The text of a C-style quoted path, after its opening quote, as `git diff`
/// writes a path with a space, a quote, a backslash or a byte outside ASCII:
/// `\"`, `\\`, `\t`, `\n` and `\ooo` octal bytes, read back as UTF-8.
fn unquote(quoted: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = quoted.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some(d @ '0'..='7') => {
                    let mut value = d as u32 - '0' as u32;
                    for _ in 0..2 {
                        match chars.next_if(|n| ('0'..='7').contains(n)) {
                            Some(n) => value = value * 8 + (n as u32 - '0' as u32),
                            None => break,
                        }
                    }
                    bytes.push(value as u8);
                }
                Some('a') => bytes.push(0x07),
                Some('b') => bytes.push(0x08),
                Some('f') => bytes.push(0x0c),
                Some('n') => bytes.push(b'\n'),
                Some('r') => bytes.push(b'\r'),
                Some('t') => bytes.push(b'\t'),
                Some('v') => bytes.push(0x0b),
                Some(other) => {
                    let mut buf = [0; 4];
                    bytes.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
                }
                None => {}
            },
            other => {
                let mut buf = [0; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The path a `diff --git a/<path> b/<path>` line names, after its prefix: the
/// new side's, found at the quoted `b/` or, with both sides the same, at the
/// middle of the line. A rename's own path comes from its `rename to` line.
fn diff_git_path(rest: &str) -> Option<String> {
    if let Some(at) = rest.rfind(" \"b/") {
        return Some(unquote(&rest[at + 4..]));
    }
    let middle = rest.len().checked_sub(1)? / 2;
    let (a, b) = (rest.get(..middle)?, rest.get(middle..)?);
    let b = b.strip_prefix(' ')?;
    let b = b.strip_prefix("b/")?;
    (a.strip_prefix("a/") == Some(b)).then(|| b.to_string())
}

/// The thread every comment on a request's conversation is in: a comment
/// on the request and a review body are flat on both forges, so a reply to
/// any of them answers the conversation.
pub(crate) const CONVERSATION: &str = "conversation";

/// What every comment an Ariadne review posts ends on (reviewing-a-request): an
/// HTML comment, which the forge renders as nothing. It is what tells the
/// review's comments from the user's own, which share the login, and it lives
/// on the forge with the comment: a review stopped and started again, whose row
/// went in between, still knows its own findings.
pub(crate) const REVIEW_MARK: &str = "<!-- ariadne:review -->";

/// What the review's one summary comment ends on beside [`REVIEW_MARK`]: how
/// a review that has no record of its summary finds it again, to edit it
/// rather than post a second.
pub(crate) const SUMMARY_MARK: &str = "<!-- ariadne:review-summary -->";

/// `body` signed as a review's, or as its summary's.
pub(crate) fn signed(body: &str, summary: bool) -> String {
    match summary {
        true => format!("{body}\n\n{SUMMARY_MARK}\n{REVIEW_MARK}"),
        false => format!("{body}\n\n{REVIEW_MARK}"),
    }
}

/// How a body reads once its signature is taken off: the text, and whether
/// a review signed it, as its summary or not. Only the trailing marks
/// [`signed`] writes count: a comment that quotes a mark anywhere else, or
/// ends on one in a code span, is signed by nobody, and keeps its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Signature {
    pub text: String,
    pub review: bool,
    pub summary: bool,
}

pub(crate) fn signature(body: &str) -> Signature {
    let unsigned = Signature {
        text: body.to_string(),
        review: false,
        summary: false,
    };
    let Some(rest) = body.trim_end().strip_suffix(REVIEW_MARK) else {
        return unsigned;
    };
    let (rest, summary) = match rest.trim_end_matches('\n').strip_suffix(SUMMARY_MARK) {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    // `signed` leaves a blank line between the text and the marks, but a
    // retry that carries no text of its own (`REVIEW_MARK` alone) leaves
    // nothing before the mark at all: empty text needs no blank line to
    // its left.
    let text = match rest.strip_suffix("\n\n") {
        Some(text) => text,
        None if rest.is_empty() => rest,
        None => return unsigned,
    };
    Signature {
        text: text.to_string(),
        review: true,
        summary,
    }
}

/// `body` without the marks a review signs it with: what a reader is shown.
pub(crate) fn unsigned(body: &str) -> String {
    signature(body).text
}

/// A forge repository as the fetch names it, `host/owner/name`, split into
/// its three parts. A nested owner, a group path, reads as one `owner`
/// whole.
pub(crate) fn split_slug(slug: &str) -> Result<(&str, &str, &str), String> {
    let (host, path) = slug
        .split_once('/')
        .ok_or_else(|| format!("{slug} names no forge host"))?;
    let (owner, name) = path
        .rsplit_once('/')
        .ok_or_else(|| format!("{slug} names no owner"))?;
    Ok((host, owner, name))
}

#[derive(Debug, Clone, Hash)]
pub struct ForgePullRequest {
    pub number: i64,
    pub url: String,
    pub title: String,
    /// The request's description; empty where it has none.
    pub body: String,
    pub author_login: String,
    pub state: String,
    pub draft: bool,
    pub head_branch: String,
    pub head_sha: String,
    pub head_repo: Option<String>,
    pub base_branch: String,
    pub checks: String,
    pub review_decision: String,
    /// The forge's own mergeability of the head now (reviewing-a-request):
    /// `clean`, `blocked`, `dirty` or `unknown` where the forge has not
    /// finished computing it. Read from the forge's own evidence alone, never
    /// derived from `checks` or `review_decision`.
    pub mergeable: String,
    pub opened_at: String,
    /// When the forge last saw the request move.
    pub updated_at: String,
    /// The commit a merged request landed as; None on an open one.
    pub merge_sha: Option<String>,
}

/// What a repository fetch lists: every open request, and the numbers of
/// the ones that ask for the user's review (reviewing-a-request).
#[derive(Debug, Clone, Default)]
pub struct Listed {
    pub open: Vec<ForgePullRequest>,
    pub requested: std::collections::HashSet<i64>,
}

pub(crate) fn role(author: &str, integration: &ForgeIntegration) -> &'static str {
    if integration
        .login
        .as_deref()
        .is_some_and(|login| author.eq_ignore_ascii_case(login))
    {
        "author"
    } else {
        "reviewer"
    }
}

/// Start to work on `pull`, a request of `integration`'s repository: the
/// row that keeps Ariadne's bookkeeping of it, created where none is
/// (pull-requests), with the task that opened it where one did. Answers the
/// row, and whether it is new.
pub(crate) async fn start_work(
    store: &Store,
    integration: &ForgeIntegration,
    pull: &ForgePullRequest,
    origin_task_id: Option<String>,
) -> Result<(PullRequestRow, bool), String> {
    let reference = PullRequestRef::parse(&pull.url, integration)
        .filter(|reference| reference.number == pull.number)
        .ok_or_else(|| "the forge returned a pull request outside this repository".to_string())?;
    store
        .upsert_pull_request(NewPullRequest {
            repository_id: reference.repository_id,
            number: reference.number,
            url: pull.url.clone(),
            role: role(&pull.author_login, integration).into(),
            origin_task_id,
        })
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integration(login: Option<&str>) -> ForgeIntegration {
        ForgeIntegration {
            repository_id: String::new(),
            kind: "github".into(),
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: login.map(str::to_string),
            webhook_id: None,
            webhook_secret: None,
            webhook_url: None,
            webhook_state: String::new(),
            webhook_error: None,
            webhook_last_delivery_at: None,
            fetch_error: None,
            webhook_enabled: true,
            poll_interval_minutes: None,
            webhook_rights_refused: false,
            detected_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn an_integrations_author_is_its_author_and_everyone_else_is_a_reviewer() {
        let signed_in = integration(Some("me"));
        for author in ["me", "ME"] {
            assert_eq!(role(author, &signed_in), "author");
        }
        for author in ["dependabot[bot]", "alice"] {
            assert_eq!(role(author, &signed_in), "reviewer");
        }
        assert_eq!(role("me", &integration(None)), "reviewer");
    }

    /// The lines a diff shows on its new side are the added and kept lines
    /// of each hunk, numbered as the new file numbers them: a removed line
    /// is not one of them, nor a line past a hunk's end, nor any line of a
    /// file the diff does not touch, nor of one it deletes. A hunk with no
    /// count shows its one line.
    #[test]
    fn a_diff_shows_the_new_side_lines_of_its_hunks_and_nothing_else() {
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,4 +10,5 @@ fn kept() {
 kept
-gone
+added
+added too
 kept
@@ -40 +41 @@ fn one() {
-old
+new
diff --git a/img.bin b/img.bin
index 1111111..2222222 100644
Binary files a/img.bin and b/img.bin differ
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-gone
diff --git a/new.txt b/new.txt
new file mode 100644
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+first
+second
";
        let shown = ShownLines::parse(diff);
        for line in 10..=14 {
            assert!(
                shown.shows("src/lib.rs", line),
                "line {line} of the first hunk"
            );
        }
        assert!(!shown.shows("src/lib.rs", 9), "before the first hunk");
        assert!(!shown.shows("src/lib.rs", 15), "past the first hunk");
        assert!(
            shown.shows("src/lib.rs", 41),
            "a hunk with no count shows its one line"
        );
        assert!(!shown.shows("src/lib.rs", 40));
        assert!(shown.shows("new.txt", 1) && shown.shows("new.txt", 2));
        assert!(!shown.shows("new.txt", 3));
        assert!(!shown.shows("gone.txt", 1), "a deleted file shows nothing");
        assert_eq!(
            shown.ranges("gone.txt").as_deref(),
            Some(""),
            "a deleted file is in the diff"
        );
        assert_eq!(
            shown.ranges("img.bin").as_deref(),
            Some(""),
            "a binary file"
        );
        assert!(
            !shown.shows("other.rs", 1),
            "a file the diff does not touch"
        );
        assert_eq!(ShownLines::parse(""), ShownLines::default());
        assert_eq!(shown.ranges("src/lib.rs").as_deref(), Some("10-14, 41"));
        assert_eq!(shown.ranges("other.rs"), None);
    }

    /// A path `git diff` quotes reads back as the file's own name.
    #[test]
    fn a_quoted_path_reads_back_unquoted() {
        let diff = "\
+++ \"b/my \\\"odd\\\" \\\\ f\\303\\251.txt\"
@@ -1 +1,2 @@
 a
+b
";
        let shown = ShownLines::parse(diff);
        assert!(shown.shows("my \"odd\" \\ fé.txt", 2));
        let controls = "+++ \"b/a\\rb\\001\\fc\\vd\\be\\af.txt\"\n@@ -1 +1 @@\n+x\n";
        assert!(ShownLines::parse(controls).shows("a\rb\u{1}\u{c}c\u{b}d\u{8}e\u{7}f.txt", 1));
    }

    /// An added line that reads like a `+++` header is hunk content, not a
    /// file header: later hunks stay on the edited file.
    #[test]
    fn an_added_line_that_looks_like_a_header_is_content() {
        let diff = "\
diff --git a/f.txt b/f.txt
--- a/f.txt
+++ b/f.txt
@@ -1,2 +1,2 @@
-one
+++ \"b/other.txt\"
 two
@@ -20 +20 @@
-x
+y
";
        let shown = ShownLines::parse(diff);
        assert!(shown.shows("f.txt", 20));
        assert!(!shown.shows("other.txt", 20));
        assert_eq!(shown.ranges("other.txt"), None);
    }

    /// A pure rename has no `+++` header, and a path of many bytes must not
    /// split a character: the destination is in the diff, with no shown line.
    #[test]
    fn a_pure_rename_names_its_destination_and_any_path_parses() {
        let diff = "diff --git a/a b/ééééé\nsimilarity index 100%\nrename from a\nrename to ééééé\n\
                    diff --git a/old.txt b/new.txt\nsimilarity index 100%\nrename from old.txt\n\
                    rename to new.txt\ndiff --git a/x b/\"q\\303\\251\"\nrename to \"q\\303\\251\"\n";
        let shown = ShownLines::parse(diff);
        for path in ["ééééé", "new.txt", "qé"] {
            assert_eq!(shown.ranges(path).as_deref(), Some(""), "{path}");
        }
        assert_eq!(shown.ranges("old.txt"), None);
    }

    /// A file the change empties is in the diff but shows no line.
    #[test]
    fn an_emptied_file_is_present_with_no_shown_lines() {
        let diff = "+++ b/empty.txt\n@@ -1,2 +0,0 @@\n-a\n-b\n";
        let shown = ShownLines::parse(diff);
        assert_eq!(shown.ranges("empty.txt").as_deref(), Some(""));
        assert!(!shown.shows("empty.txt", 1));
    }

    /// A body a review signed reads back as its text and its marks, as a
    /// finding or as the summary.
    #[test]
    fn a_signed_body_reads_back_as_its_text_and_its_marks() {
        let finding = signature(&signed("**[P1] Untested**\n\nNo test.", false));
        assert_eq!(
            finding,
            Signature {
                text: "**[P1] Untested**\n\nNo test.".into(),
                review: true,
                summary: false,
            }
        );
        let summary = signature(&signed("No findings.", true));
        assert_eq!(summary.text, "No findings.");
        assert!(summary.review && summary.summary);
    }

    /// Only the trailing marks `signed` writes sign a body
    /// (reviewing-a-request): a reply that quotes a mark, mid-text or in a code
    /// span it ends on, is signed by nobody and keeps its text whole.
    #[test]
    fn a_quoted_mark_signs_nothing_and_keeps_its_text() {
        for body in [
            format!("Mid-text `{REVIEW_MARK}` is quoted."),
            format!("Ends on a code span: `{REVIEW_MARK}`"),
            format!("Quotes the summary's: {SUMMARY_MARK}"),
            format!("No blank line before it {REVIEW_MARK}"),
        ] {
            let read = signature(&body);
            assert!(!read.review && !read.summary, "{body}");
            assert_eq!(read.text, body);
        }
    }

    /// The retry a refused review takes carries the mark alone, no blank
    /// line before it: it still reads back as the review's, with no text
    /// of its own, rather than as an unsigned reply that quotes the mark
    /// (reviewing-a-request).
    #[test]
    fn the_review_mark_alone_reads_back_as_signed_with_no_text() {
        let read = signature(REVIEW_MARK);
        assert_eq!(
            read,
            Signature {
                text: String::new(),
                review: true,
                summary: false,
            }
        );
    }

    /// A trailer a coding agent's skill appends, an emoji or a markdown link
    /// in it or not, and the blank line before it, are stripped; a second
    /// trailer right above the first goes too, with its own blank line.
    #[test]
    fn strip_trailers_takes_off_a_trailing_trailer_and_the_blank_line_before_it() {
        assert_eq!(
            strip_trailers(
                "Fixes widgets.\n\n\
                 🤖 Generated with [Claude Code](https://claude.com/claude-code)\n\n\
                 Co-Authored-By: Claude Sonnet 5 <noreply@anthropic.com>"
            ),
            "Fixes widgets."
        );
        assert_eq!(
            strip_trailers("Fixes widgets.\n\nGenerated with Claude Code"),
            "Fixes widgets."
        );
        assert_eq!(
            strip_trailers("Fixes widgets.\n\nSigned-off-by: a-tool <bot@example.com>"),
            "Fixes widgets."
        );
    }

    /// Text with no trailing trailer is answered whole, trailing blank
    /// lines of its own included.
    #[test]
    fn strip_trailers_leaves_text_with_no_trailer_whole() {
        let text = "Fixes widgets.\n\nSee also Generated.md for context.\n\n";
        assert_eq!(strip_trailers(text), text);
    }
}
