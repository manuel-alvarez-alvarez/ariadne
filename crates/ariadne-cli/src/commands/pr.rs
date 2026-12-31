//! Pull request commands: the open requests of the enabled repositories,
//! read live off the forge and narrowed to the user's own or to the ones
//! that ask for their review (pull-requests, reviewing-a-request), as the
//! desktop's Pull requests tab narrows them. Ariadne keeps a request only while
//! it works on it, and nothing here adds or removes one: that is all automatic.
use std::time::{Duration, Instant};

use super::{
    DEFAULT, follow, parse_effort, parse_model, query_path,
    resolve::{self, Kind},
};
use crate::error::Failure;
use crate::output::listing::Listing;
use crate::output::{
    Column, Format, Kv, UNCAPPED, col, dash, moment, ok_id_line, print, print_kv, view, yes_no,
};
use anyhow::Result;
use ariadne_api::pull_requests::{
    PullRequestDto, PullRequestListQuery, PullRequestMatchDto, PullRequestPageDto,
};
use ariadne_api::sessions::{SessionPageDto, SessionPageQuery};
use ariadne_client::Client;
use clap::Subcommand;
use serde_json::json;

const COLUMNS: &[Column] = &[
    col("id", UNCAPPED).id(),
    col("repository", 26),
    col("number", UNCAPPED),
    col("title", 48).title(),
    col("branches", 32),
    col("author", 20),
    col("ariadne", 10),
    col("draft", 6),
    col("checks", 10),
    col("review decision", 20),
    col("unanswered comments", 10),
    col("updated", 24),
    col("session", UNCAPPED).id(),
];

/// How long `pr review --attach` waits for the scheduler to start the review
/// session it just woke, and how often it looks again.
const ATTACH_TIMEOUT: Duration = Duration::from_secs(30);
const ATTACH_POLL: Duration = Duration::from_millis(500);
#[derive(Subcommand)]
pub(crate) enum PrCommand {
    /// List the open pull requests: every one, yours, or the ones that ask for your review
    Ls {
        #[arg(long)]
        repo: Option<String>,
        /// Only your own requests
        #[arg(long, conflicts_with = "review_requests")]
        mine: bool,
        /// Only the requests that ask for your review
        #[arg(long)]
        review_requests: bool,
        #[arg(long)]
        watch: bool,
    },
    /// Show every field of one open pull request
    Inspect {
        /// The repository, by id or path
        repo: String,
        number: i64,
    },
    /// Search the open requests of an enabled repository that are not yours
    Search {
        #[arg(long)]
        repo: String,
        query: String,
    },
    /// Fetch requests of one repository or all enabled repositories
    Refresh {
        #[arg(long)]
        repo: Option<String>,
    },
    /// Ask Ariadne to review a request of your own, or stop its review
    /// (reviewing-a-request)
    Review {
        /// The repository, by id or path
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
        repo: String,
        /// The request's number
        number: i64,
        /// What the review runs on: AGENT:MODEL — required without `--stop` or `--again`,
        /// since every review starts manually
        #[arg(long, value_name = "MODEL", value_parser = parse_review_model, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: Option<String>,
        /// The reasoning effort that model is run at
        #[arg(long, value_name = "EFFORT", value_parser = parse_effort, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::efforts))]
        effort: Option<String>,
        /// A skill the review loads beside `pr-reviewer`; repeatable
        #[arg(long = "skill", value_name = "SKILL", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::skill_names))]
        skills: Vec<String>,
        /// Open the review session's console once it starts
        #[arg(long)]
        attach: bool,
        /// Stop Ariadne's review of the request
        #[arg(long, conflicts_with_all = ["model", "effort", "skills", "attach"])]
        stop: bool,
        /// Request another round on the current head
        #[arg(long, conflicts_with_all = ["model", "effort", "skills", "attach", "stop"])]
        again: bool,
    },
    /// Ask Ariadne to keep an open request by hand, or stop
    /// (babysitting-a-request-by-hand)
    Babysit {
        /// The repository, by id or path
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
        repo: String,
        /// The request's number
        number: i64,
        /// What the keeper session runs on: AGENT:MODEL — required with no
        /// `--stop` or `--again`, since every keeper session starts manually
        #[arg(long, value_name = "MODEL", value_parser = parse_review_model, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: Option<String>,
        /// The reasoning effort that model is run at
        #[arg(long, value_name = "EFFORT", value_parser = parse_effort, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::efforts))]
        effort: Option<String>,
        /// A skill the keeper session loads beside `pr-babysit`; repeatable
        #[arg(long = "skill", value_name = "SKILL", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::skill_names))]
        skills: Vec<String>,
        /// Open the keeper session's console once it starts
        #[arg(long)]
        attach: bool,
        /// Stop Ariadne's keeper session on the request
        #[arg(long, conflicts_with_all = ["model", "effort", "skills", "attach"])]
        stop: bool,
        /// Wake the current keeper now
        #[arg(long, conflicts_with_all = ["model", "effort", "skills", "attach", "stop"])]
        again: bool,
    },
}

/// `pr review --model`: the same spelling every `--model` takes, with
/// `default` refused — a review pins a model of its own, never "whatever the
/// agent runs".
fn parse_review_model(s: &str) -> std::result::Result<String, String> {
    if s == DEFAULT {
        return Err("`default` is no model — a model is required".into());
    }
    parse_model(s)
}

async fn repository(client: &Client, repo: Option<String>) -> Result<Option<String>> {
    match repo {
        Some(repo) => Ok(Some(resolve::id(client, Kind::Repo, &repo).await?)),
        None => Ok(None),
    }
}
/// "you" on a request of the user's own, the forge login otherwise.
fn author_label(r: &PullRequestDto) -> String {
    match r.role.as_str() {
        "author" => "you".to_string(),
        _ => r.author_login.clone(),
    }
}

/// `head → base`, as `pr ls` and `pr inspect` both name the branches.
fn branches_label(head: &str, base: &str) -> String {
    format!("{head} → {base}")
}

/// The skills a review loads beside `pr-reviewer`, or a dash where it loads
/// none of its own.
fn review_skills_label(skills: &[String]) -> String {
    match skills.is_empty() {
        true => "-".into(),
        false => skills.join(", "),
    }
}

/// The skills a keeper session loads beside `pr-babysit`, or a dash where
/// it loads none of its own.
fn babysit_skills_label(skills: &[String]) -> String {
    match skills.is_empty() {
        true => "-".into(),
        false => skills.join(", "),
    }
}

/// What Ariadne does with a request, for `pr ls`'s `ariadne` column: keeps
/// it for a task (workflows), reviews it — out of a review request or a
/// self-review asked by hand (reviewing-a-request) — babysits it by hand
/// (babysitting-a-request-by-hand), both of the last two together, or nothing.
fn ariadne_label(r: &PullRequestDto) -> String {
    if r.origin_task_id.is_some() {
        return "keeps".to_string();
    }
    let mut parts: Vec<&str> = Vec::new();
    // A row of another's request is tracked only because it asks for my
    // review; a row of mine is tracked because the user asked Ariadne's
    // own self-review. Either way that is what "reviews" names.
    if r.id.is_some() && (r.role != "author" || r.review_asked) {
        parts.push("reviews");
    }
    if r.babysit_asked {
        parts.push("babysits");
    }
    match parts.is_empty() {
        true => "-".to_string(),
        false => parts.join(", "),
    }
}

/// What `pr inspect` prints: a hand-written block in a reading order, the
/// body last after a `---` line, the way `goal inspect` prints a
/// description.
fn inspect_rows(row: &PullRequestDto) -> Vec<(&'static str, Kv)> {
    vec![
        ("number", row.number.to_string().into()),
        ("title", Kv::title(row.title.clone())),
        ("repository", Kv::id(row.repository_id.clone())),
        ("author", author_label(row).into()),
        ("state", row.state.clone().into()),
        ("draft", yes_no(row.draft, "no").into()),
        (
            "branches",
            branches_label(&row.head_branch, &row.base_branch).into(),
        ),
        ("head", row.head_sha.clone().into()),
        ("checks", row.checks.clone().into()),
        ("review decision", row.review_decision.clone().into()),
        (
            "unanswered comments",
            row.unanswered_comments.to_string().into(),
        ),
        ("ariadne review", yes_no(row.review_asked, "no").into()),
        (
            "review task",
            Kv::id(dash(
                row.operations
                    .iter()
                    .find(|o| o.operation == ariadne_core::workflow::PrOperation::Review)
                    .map(|o| o.task_id.as_str()),
            )),
        ),
        ("review model", dash(row.review_model.as_deref()).into()),
        (
            "review skills",
            review_skills_label(&row.review_skills).into(),
        ),
        ("ariadne babysit", yes_no(row.babysit_asked, "no").into()),
        (
            "babysit task",
            Kv::id(dash(
                row.operations
                    .iter()
                    .find(|o| o.operation == ariadne_core::workflow::PrOperation::Babysit)
                    .map(|o| o.task_id.as_str()),
            )),
        ),
        ("babysit model", dash(row.babysit_model.as_deref()).into()),
        (
            "babysit skills",
            babysit_skills_label(&row.babysit_skills).into(),
        ),
        ("session", Kv::id(dash(row.session_id.as_deref()))),
        ("kept by", Kv::id(dash(row.origin_task_id.as_deref()))),
        ("url", row.url.clone().into()),
        ("opened", Kv::meta(moment(&row.opened_at))),
        ("updated", Kv::meta(moment(&row.updated_at))),
        ("body", format!("\n---\n{}", row.body).into()),
    ]
}

fn inspect(row: &PullRequestDto, format: Format) -> Result<()> {
    print(format, row, || print_kv(&inspect_rows(row)))
}
/// Every request `query` leaves, read page by page until the last one.
async fn every_page(client: &Client, query: &PullRequestListQuery) -> Result<Vec<PullRequestDto>> {
    let mut rows = Vec::new();
    let mut cursor = None;
    loop {
        let page: PullRequestPageDto = client
            .get_json(&query_path(
                "/v1/pull-requests",
                &PullRequestListQuery {
                    cursor,
                    ..query.clone()
                },
            )?)
            .await?;
        rows.extend(page.pull_requests);
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(rows),
        }
    }
}

async fn list(client: &Client, query: &PullRequestListQuery, format: Format) -> Result<()> {
    listing(client, query).await?.print(format)
}

async fn listing(client: &Client, query: &PullRequestListQuery) -> Result<Listing> {
    let rows = every_page(client, query).await?;
    Listing::of(&rows, COLUMNS, ls_row, "No pull requests")
}

/// What `pr ls` asks for, with its repository resolved on `client`.
async fn ls_query(
    client: &Client,
    repo: Option<String>,
    mine: bool,
    review_requests: bool,
) -> Result<PullRequestListQuery> {
    // Every open request with neither flag, as the desktop's All.
    let (role, requested) = match (mine, review_requests) {
        (true, _) => (Some("author".into()), None),
        (_, true) => (Some("reviewer".into()), Some(true)),
        _ => (None, None),
    };
    Ok(PullRequestListQuery {
        repo: repository(client, repo).await?,
        role,
        task: None,
        requested,
        q: None,
        cursor: None,
    })
}

/// `pr ls`, as one host answers it.
pub(crate) async fn ls(
    client: &Client,
    repo: Option<String>,
    mine: bool,
    review_requests: bool,
) -> Result<Listing> {
    let query = ls_query(client, repo, mine, review_requests).await?;
    listing(client, &query).await
}

const SEARCH: &[Column] = &[
    col("number", UNCAPPED).id(),
    col("title", 48).title(),
    col("author", 24),
    col("tracked", 8),
    col("url", 60),
];

/// `pr search`, as one host answers it.
pub(crate) async fn search(client: &Client, repo: &str, query: &str) -> Result<Listing> {
    let repo = resolve::id(client, Kind::Repo, repo).await?;
    let path = query_path(
        &format!("/v1/repositories/{repo}/pull-requests/search"),
        &json!({"q": query}),
    )?;
    let rows: Vec<PullRequestMatchDto> = client.get_json(&path).await?;
    Listing::of(
        &rows,
        SEARCH,
        |r| {
            vec![
                r.number.to_string(),
                r.title.clone(),
                r.author_login.clone(),
                r.tracked.to_string(),
                r.url.clone(),
            ]
        },
        "No matching pull requests",
    )
}

/// One row of `pr ls`.
fn ls_row(r: &PullRequestDto) -> Vec<String> {
    vec![
        r.id.clone().unwrap_or_else(|| "-".into()),
        r.repository_id.clone(),
        r.number.to_string(),
        r.title.clone(),
        branches_label(&r.head_branch, &r.base_branch),
        author_label(r),
        ariadne_label(r),
        r.draft.to_string(),
        r.checks.clone(),
        r.review_decision.clone(),
        r.unanswered_comments.to_string(),
        r.updated_at.clone(),
        dash(r.session_id.as_deref()),
    ]
}
pub(crate) async fn run(client: &Client, command: PrCommand, format: Format) -> Result<()> {
    match command {
        PrCommand::Ls {
            repo,
            mine,
            review_requests,
            watch,
        } => {
            let query = ls_query(client, repo, mine, review_requests).await?;
            if watch {
                follow::watch(
                    client,
                    "/v1/events/stream",
                    |event| event.event.starts_with("pull_request_"),
                    async || list(client, &query, format).await,
                )
                .await
            } else {
                list(client, &query, format).await
            }
        }
        PrCommand::Inspect { repo, number } => {
            let repo = resolve::id(client, Kind::Repo, &repo).await?;
            inspect(
                &client
                    .get_json(&format!("/v1/repositories/{repo}/pull-requests/{number}"))
                    .await?,
                format,
            )
        }
        PrCommand::Search { repo, query } => search(client, &repo, &query).await?.print(format),
        PrCommand::Refresh { repo } => {
            let path = query_path(
                "/v1/pull-requests/refresh",
                &json!({"repo": repository(client, repo).await?}),
            )?;
            client
                .send_no_content::<()>(http::Method::POST, &path, None)
                .await?;
            print(format, &json!({"requested": true}), || {
                outln!("Refresh requested")
            })
        }
        PrCommand::Review {
            repo,
            number,
            model,
            effort,
            skills,
            attach,
            stop,
            again,
        } => {
            let repo_id = resolve::id(client, Kind::Repo, &repo).await?;
            if again {
                client
                    .send_no_content::<()>(
                        http::Method::POST,
                        &format!("/v1/repositories/{repo_id}/pull-requests/{number}/review-round"),
                        None,
                    )
                    .await?;
                return print(format, &json!({"requested": true}), || {
                    outln!("Review round asked on {repo_id} #{number}.");
                });
            }
            let request = review_request(stop, model, effort, skills)?;
            let pull: PullRequestDto = client
                .put_json(&review_path(&repo_id, number), &request)
                .await?;
            if attach {
                let pull_request_id = pull.id.clone().ok_or_else(|| {
                    anyhow::anyhow!("the request carries no id to attach a review to")
                })?;
                let session_id = wait_for_review_session(client, &pull_request_id).await?;
                return crate::commands::console::attach(client, &session_id).await;
            }
            // A row of nobody's own has no id to show; the number still
            // names the request a `--stop` on it answered about.
            let id = pull.id.clone().unwrap_or_else(|| pull.number.to_string());
            let verb = if stop { "stopped" } else { "asked" };
            print(format, &pull, || {
                outln!("{}", ok_id_line(view().color, view().quiet, verb, &id))
            })
        }
        PrCommand::Babysit {
            repo,
            number,
            model,
            effort,
            skills,
            attach,
            stop,
            again,
        } => {
            let repo_id = resolve::id(client, Kind::Repo, &repo).await?;
            if again {
                client
                    .send_no_content::<()>(
                        http::Method::POST,
                        &format!("/v1/repositories/{repo_id}/pull-requests/{number}/keeper-turn"),
                        None,
                    )
                    .await?;
                return print(format, &json!({"requested": true}), || {
                    outln!("Keeper turn asked on {repo_id} #{number}.")
                });
            }
            let request = babysit_request(stop, model, effort, skills)?;
            let pull: PullRequestDto = client
                .put_json(&babysit_path(&repo_id, number), &request)
                .await?;
            if attach {
                let pull_request_id = pull.id.clone().ok_or_else(|| {
                    anyhow::anyhow!("the request carries no id to attach a keeper session to")
                })?;
                let session_id = wait_for_keeper_session(client, &pull_request_id).await?;
                return crate::commands::console::attach(client, &session_id).await;
            }
            let id = pull.id.clone().unwrap_or_else(|| pull.number.to_string());
            let verb = if stop { "stopped" } else { "asked" };
            print(format, &pull, || {
                outln!("{}", ok_id_line(view().color, view().quiet, verb, &id))
            })
        }
    }
}

/// The body `pr review` sends: `{asked: false}` alone for `--stop` — no
/// pin and no skills travel with a request to stop, as the desktop's own
/// Stop review sends — else `{asked: true, model, effort, skills}` on the
/// pin the caller gave. Every review starts manually now, so `--model` is
/// required with no `--stop` (reviewing-a-request): there is no repository pin
/// to fall back to any more.
fn review_request(
    stop: bool,
    model: Option<String>,
    effort: Option<String>,
    skills: Vec<String>,
) -> Result<serde_json::Value> {
    if stop {
        return Ok(json!({"asked": false}));
    }
    let model = model.ok_or_else(|| {
        Failure::usage("no --model was given: a review needs one, as agent:model").err()
    })?;
    Ok(json!({"asked": true, "model": model, "effort": effort, "skills": skills}))
}

fn review_path(repo_id: &str, number: i64) -> String {
    format!("/v1/repositories/{repo_id}/pull-requests/{number}/ariadne-review")
}

/// The body `pr babysit` sends, the same shape `review_request` builds
/// (babysitting-a-request-by-hand).
fn babysit_request(
    stop: bool,
    model: Option<String>,
    effort: Option<String>,
    skills: Vec<String>,
) -> Result<serde_json::Value> {
    if stop {
        return Ok(json!({"asked": false}));
    }
    let model = model.ok_or_else(|| {
        Failure::usage("no --model was given: a keeper session needs one, as agent:model").err()
    })?;
    Ok(json!({"asked": true, "model": model, "effort": effort, "skills": skills}))
}

fn babysit_path(repo_id: &str, number: i64) -> String {
    format!("/v1/repositories/{repo_id}/pull-requests/{number}/ariadne-babysit")
}

/// `pr review --attach`: polls `GET /v1/sessions?pull_request=` until the
/// scheduler has started, or resumed, the review session it just woke, the
/// session comes from a later scheduler tick, never the route's own answer.
///
/// The query asks for live sessions alone: it carries no `all`, since a
/// session a `--stop` just before this took down still answers that filter
/// for a moment, and `all` would hand it back as though it were the new
/// one — this poll would then attach to a console already gone rather than
/// waiting for the one the ask on this line started.
async fn wait_for_review_session(client: &Client, pull_request_id: &str) -> Result<String> {
    poll_review_session(
        client,
        pull_request_id,
        ariadne_core::Seat::Reviewer,
        ATTACH_TIMEOUT,
        ATTACH_POLL,
    )
    .await
}

/// `pr babysit --attach`: the same poll `wait_for_review_session` runs,
/// since both wait for the one live session the scheduler starts on a
/// request Ariadne has just been asked to work on
/// (babysitting-a-request-by-hand). Filtered to its own seat: a row can carry a
/// reviewer and a keeper session at once (babysitting-a-request-by-hand,
/// "Keeper seat"), and each `--attach` opens its own, never the other's.
async fn wait_for_keeper_session(client: &Client, pull_request_id: &str) -> Result<String> {
    poll_review_session(
        client,
        pull_request_id,
        ariadne_core::Seat::Keeper,
        ATTACH_TIMEOUT,
        ATTACH_POLL,
    )
    .await
}

async fn poll_review_session(
    client: &Client,
    pull_request_id: &str,
    seat: ariadne_core::Seat,
    timeout: Duration,
    poll: Duration,
) -> Result<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let page: SessionPageDto = client
            .get_json(&query_path(
                "/v1/sessions",
                &SessionPageQuery {
                    pull_request: Some(pull_request_id.to_string()),
                    seat: Some(seat),
                    ..SessionPageQuery::default()
                },
            )?)
            .await?;
        if let Some(session) = page.sessions.into_iter().next() {
            return Ok(session.id);
        }
        if Instant::now() >= deadline {
            anyhow::bail!(
                "no {} session appeared for pull request {pull_request_id} within {timeout:?}",
                seat.as_str()
            );
        }
        tokio::time::sleep(poll).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::to_bytes,
        extract::{Query, Request, State},
        response::IntoResponse,
        routing::{get, post, put},
    };
    use std::sync::{Arc, Mutex};

    use ariadne_api::repositories::RepositoryDto;

    fn row() -> serde_json::Value {
        json!({"id":"pull-42","repository_id":"repo-1","number":42,"url":"https://github.com/acme/widgets/pull/42","title":"Fix widgets","author_login":"me","role":"author","state":"open","draft":false,"head_branch":"fix","head_sha":"abc","head_repo":null,"base_branch":"main","checks":"none","review_decision":"none","unanswered_comments":0,"ready":false,"origin_task_id":null,"opened_at":"2026-10-01","updated_at":"2026-10-07"})
    }
    type Calls = Arc<Mutex<Vec<(String, String, serde_json::Value)>>>;
    async fn answer(State(calls): State<Calls>, request: Request) -> axum::response::Response {
        let method = request.method().to_string();
        let uri = request.uri().to_string();
        let body = to_bytes(request.into_body(), 1024 * 1024).await.unwrap();
        let body = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
        calls
            .lock()
            .unwrap()
            .push((method.clone(), uri.clone(), body));
        if method == "DELETE" {
            return http::StatusCode::NO_CONTENT.into_response();
        }
        if uri.starts_with("/v1/pull-requests/refresh") {
            return http::StatusCode::ACCEPTED.into_response();
        }
        let payload = if uri == "/v1/repositories" {
            json!([crate::commands::fixtures::repository(
                "repo-1",
                "/work/widgets",
                "main"
            )])
        } else if uri.contains("/search") {
            json!([{"number":42,"title":"Fix widgets","author_login":"me","role":"author","tracked":true,"url":"https://github.com/acme/widgets/pull/42"}])
        } else if method == "GET"
            && (uri.starts_with("/v1/pull-requests?") || uri == "/v1/pull-requests")
        {
            json!({"pull_requests": [row()], "next_cursor": null})
        } else if method == "GET" && !uri.ends_with("/pull-requests/42") {
            json!([row()])
        } else {
            row()
        };
        axum::Json(payload).into_response()
    }
    /// The daemon sends the list in pages, and `pr ls` prints every row of
    /// every page: it follows each cursor until the last page, which has none.
    #[tokio::test]
    async fn pr_ls_follows_every_cursor_and_prints_every_row() {
        async fn pages(
            State(calls): State<Calls>,
            Query(query): Query<PullRequestListQuery>,
        ) -> axum::Json<serde_json::Value> {
            calls.lock().unwrap().push((
                "GET".into(),
                query.cursor.clone().unwrap_or_default(),
                serde_json::Value::Null,
            ));
            let mut first = row();
            first["number"] = json!(1);
            let mut second = row();
            second["number"] = json!(2);
            axum::Json(match query.cursor.as_deref() {
                None => json!({"pull_requests": [first], "next_cursor": "page-2"}),
                Some(_) => json!({"pull_requests": [second], "next_cursor": null}),
            })
        }
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/pull-requests", get(pages))
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let query = PullRequestListQuery {
            role: Some("author".into()),
            ..PullRequestListQuery::default()
        };
        let rows = every_page(&client, &query).await.unwrap();
        server.abort();
        assert_eq!(rows.iter().map(|r| r.number).collect::<Vec<_>>(), [1, 2]);
        let cursors: Vec<String> = calls.lock().unwrap().iter().map(|c| c.1.clone()).collect();
        assert_eq!(cursors, ["", "page-2"]);
    }

    /// `--mine` and `--review-requests` are two narrowings of one list, so
    /// asking for both is refused rather than answered with nothing.
    #[test]
    fn mine_and_review_requests_do_not_combine() {
        #[derive(clap::Parser)]
        struct Pr {
            #[command(subcommand)]
            command: PrCommand,
        }
        let parse = |argv: &[&str]| <Pr as clap::Parser>::try_parse_from(argv);
        assert!(parse(&["pr", "ls", "--mine", "--review-requests"]).is_err());
        assert!(parse(&["pr", "ls", "--mine"]).is_ok());
        assert!(parse(&["pr", "ls", "--review-requests", "--all"]).is_err());
        assert!(parse(&["pr", "add", "https://github.com/acme/widgets/pull/1"]).is_err());
        assert!(parse(&["pr", "rm", "pull-42"]).is_err());
    }

    #[tokio::test]
    async fn pr_commands_use_the_pull_request_routes_and_preserve_search_text() {
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/repositories", get(answer))
            .route("/v1/pull-requests", get(answer).post(answer))
            .route("/v1/pull-requests/{id}", get(answer))
            .route("/v1/repositories/repo-1/pull-requests/42", get(answer))
            .route("/v1/pull-requests/refresh", post(answer))
            .route("/v1/repositories/repo-1/pull-requests/search", get(answer))
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        for command in [
            PrCommand::Ls {
                repo: Some("/work/widgets".into()),
                mine: false,
                review_requests: true,
                watch: false,
            },
            PrCommand::Ls {
                repo: None,
                mine: true,
                review_requests: false,
                watch: false,
            },
            PrCommand::Ls {
                repo: None,
                mine: false,
                review_requests: false,
                watch: false,
            },
            PrCommand::Inspect {
                repo: "repo-1".into(),
                number: 42,
            },
            PrCommand::Search {
                repo: "repo-1".into(),
                query: "fix & widgets".into(),
            },
            PrCommand::Refresh {
                repo: Some("repo-1".into()),
            },
        ] {
            run(&client, command, Format::Json).await.unwrap();
        }
        server.abort();
        let calls = calls.lock().unwrap();
        assert!(calls.iter().any(|(method, path, _)| method == "GET"
            && path == "/v1/pull-requests?repo=repo-1&role=reviewer&requested=true"));
        assert!(
            calls
                .iter()
                .any(|(method, path, _)| method == "GET" && path == "/v1/pull-requests?role=author")
        );
        assert!(
            calls
                .iter()
                .any(|(method, path, _)| method == "GET" && path == "/v1/pull-requests"),
            "neither flag lists every open request"
        );
        assert!(
            calls
                .iter()
                .any(|(_, path, _)| path == "/v1/repositories/repo-1/pull-requests/42")
        );
        assert!(
            calls.iter().any(|(_, path, _)| path
                == "/v1/repositories/repo-1/pull-requests/search?q=fix+%26+widgets")
        );
        assert!(
            calls
                .iter()
                .all(|(method, _, _)| method != "DELETE" && method != "PUT"),
            "nothing adds or removes a request by hand"
        );
        assert!(
            calls.iter().any(|(method, path, _)| method == "POST"
                && path == "/v1/pull-requests/refresh?repo=repo-1")
        );
    }

    #[tokio::test]
    async fn pr_review_again_posts_an_empty_round_request() {
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/repositories", get(answer))
            .route(
                "/v1/repositories/repo-1/pull-requests/42/review-round",
                post(answer),
            )
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        run(
            &client,
            PrCommand::Review {
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: false,
                again: true,
            },
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();
        assert!(
            calls
                .lock()
                .unwrap()
                .iter()
                .any(|(method, path, body)| method == "POST"
                    && path.ends_with("/review-round")
                    && body.is_null())
        );
    }

    #[tokio::test]
    async fn pr_babysit_again_posts_an_empty_keeper_turn() {
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/repositories", get(answer))
            .route(
                "/v1/repositories/repo-1/pull-requests/42/keeper-turn",
                post(answer),
            )
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        run(
            &client,
            PrCommand::Babysit {
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: false,
                again: true,
            },
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();
        assert!(
            calls
                .lock()
                .unwrap()
                .iter()
                .any(|(method, path, body)| method == "POST"
                    && path.ends_with("/keeper-turn")
                    && body.is_null())
        );
    }

    #[test]
    fn pr_review_again_conflicts_with_every_asking_flag() {
        use clap::Parser;
        let parse = |args: &[&str]| {
            crate::cli::Cli::try_parse_from(std::iter::once("ariadne").chain(args.iter().copied()))
        };
        assert!(parse(&["pr", "review", "repo-1", "42", "--again"]).is_ok());
        for flag in ["--model", "--effort", "--skill", "--attach", "--stop"] {
            let mut args = vec!["pr", "review", "repo-1", "42", "--again", flag];
            if ["--model", "--effort", "--skill"].contains(&flag) {
                args.push("value");
            }
            assert!(parse(&args).is_err(), "{flag}");
        }
    }

    /// `--stop` is a request of its own — `{asked: false}` alone — and
    /// conflicts with every flag that asks: a reader cannot send both in one
    /// line, and neither can the parser.
    #[test]
    fn pr_review_refuses_stop_combined_with_an_asking_flag_and_a_bare_default_model() {
        #[derive(clap::Parser)]
        struct Pr {
            #[command(subcommand)]
            command: PrCommand,
        }
        let parse = |argv: &[&str]| <Pr as clap::Parser>::try_parse_from(argv);
        assert!(parse(&["pr", "review", "repo-1", "42", "--model", "stub:m"]).is_ok());
        assert!(parse(&["pr", "review", "repo-1", "42", "--stop"]).is_ok());
        assert!(
            parse(&[
                "pr", "review", "repo-1", "42", "--stop", "--model", "stub:m"
            ])
            .is_err()
        );
        assert!(parse(&["pr", "review", "repo-1", "42", "--stop", "--effort", "high"]).is_err());
        assert!(
            parse(&[
                "pr",
                "review",
                "repo-1",
                "42",
                "--stop",
                "--skill",
                "code-review"
            ])
            .is_err()
        );
        assert!(parse(&["pr", "review", "repo-1", "42", "--stop", "--attach"]).is_err());
        assert!(
            parse(&["pr", "review", "repo-1", "42", "--model", "default"]).is_err(),
            "a review pins a model of its own, never \"whatever the agent runs\""
        );
    }

    #[test]
    fn pr_babysit_again_conflicts_with_every_start_or_stop_flag() {
        #[derive(clap::Parser)]
        struct Pr {
            #[command(subcommand)]
            command: PrCommand,
        }
        for extra in [
            vec!["--model", "stub:m"],
            vec!["--effort", "high"],
            vec!["--skill", "coding"],
            vec!["--attach"],
            vec!["--stop"],
        ] {
            let mut args = vec!["pr", "babysit", "repo-1", "42", "--again"];
            args.extend(extra);
            assert!(<Pr as clap::Parser>::try_parse_from(args).is_err());
        }
        assert!(
            <Pr as clap::Parser>::try_parse_from(["pr", "babysit", "repo-1", "42", "--again"])
                .is_ok()
        );
    }

    /// `pr babysit --stop` is its own request too, and conflicts with every
    /// asking flag the same way `pr review --stop` does
    /// (babysitting-a-request-by-hand).
    #[test]
    fn pr_babysit_refuses_stop_combined_with_an_asking_flag_and_a_bare_default_model() {
        #[derive(clap::Parser)]
        struct Pr {
            #[command(subcommand)]
            command: PrCommand,
        }
        let parse = |argv: &[&str]| <Pr as clap::Parser>::try_parse_from(argv);
        assert!(parse(&["pr", "babysit", "repo-1", "42", "--model", "stub:m"]).is_ok());
        assert!(parse(&["pr", "babysit", "repo-1", "42", "--stop"]).is_ok());
        assert!(
            parse(&[
                "pr", "babysit", "repo-1", "42", "--stop", "--model", "stub:m"
            ])
            .is_err()
        );
        assert!(parse(&["pr", "babysit", "repo-1", "42", "--stop", "--attach"]).is_err());
        assert!(
            parse(&["pr", "babysit", "repo-1", "42", "--model", "default"]).is_err(),
            "a keeper session pins a model of its own, never \"whatever the agent runs\""
        );
    }

    /// `pr review --model a:m --effort high --skill code-review` sends the
    /// pin whole, and `--stop` sends `{asked: false}` with no pin and no
    /// skills: two different requests on the one route.
    #[tokio::test]
    async fn pr_review_sends_the_ask_body_with_its_pin_and_the_stop_body_alone() {
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/repositories", get(answer))
            .route(
                "/v1/repositories/repo-1/pull-requests/42/ariadne-review",
                put(answer),
            )
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        run(
            &client,
            PrCommand::Review {
                repo: "repo-1".into(),
                number: 42,
                model: Some("stub:test-model".into()),
                effort: Some("high".into()),
                skills: vec!["code-review".into()],
                attach: false,
                stop: false,
                again: false,
            },
            Format::Json,
        )
        .await
        .unwrap();
        run(
            &client,
            PrCommand::Review {
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: true,
                again: false,
            },
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        let bodies: Vec<_> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(method, path, _)| method == "PUT" && path.ends_with("/ariadne-review"))
            .map(|(_, _, body)| body.clone())
            .collect();
        assert_eq!(
            bodies,
            [
                json!({
                    "asked": true, "model": "stub:test-model", "effort": "high",
                    "skills": ["code-review"],
                }),
                json!({"asked": false}),
            ]
        );
    }

    /// `pr review` with no `--model` and no `--stop` is refused — naming the
    /// flag — rather than asking the daemon with nothing to pin a session
    /// on: every review starts manually now, so there is no repository pin
    /// to fall back to (reviewing-a-request).
    #[tokio::test]
    async fn pr_review_with_no_model_and_no_stop_is_refused() {
        let repo = crate::commands::fixtures::repository("repo-1", "/work/widgets", "main");
        let app = repo_router(repo);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let err = run(
            &client,
            PrCommand::Review {
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: false,
                again: false,
            },
            Format::Json,
        )
        .await
        .unwrap_err();
        server.abort();

        assert!(err.to_string().contains("--model"), "{err}");
    }

    /// `pr babysit --model a:m --effort high --skill coding` sends the pin
    /// whole, and `--stop` sends `{asked: false}` with no pin and no
    /// skills (babysitting-a-request-by-hand): the same two-request shape
    /// `pr review` sends, on its own route.
    #[tokio::test]
    async fn pr_babysit_sends_the_ask_body_with_its_pin_and_the_stop_body_alone() {
        let calls: Calls = Arc::default();
        let app = Router::new()
            .route("/v1/repositories", get(answer))
            .route(
                "/v1/repositories/repo-1/pull-requests/42/ariadne-babysit",
                put(answer),
            )
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        run(
            &client,
            PrCommand::Babysit {
                again: false,
                repo: "repo-1".into(),
                number: 42,
                model: Some("stub:test-model".into()),
                effort: Some("high".into()),
                skills: vec!["coding".into()],
                attach: false,
                stop: false,
            },
            Format::Json,
        )
        .await
        .unwrap();
        run(
            &client,
            PrCommand::Babysit {
                again: false,
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: true,
            },
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        let bodies: Vec<_> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(method, path, _)| method == "PUT" && path.ends_with("/ariadne-babysit"))
            .map(|(_, _, body)| body.clone())
            .collect();
        assert_eq!(
            bodies,
            [
                json!({
                    "asked": true, "model": "stub:test-model", "effort": "high",
                    "skills": ["coding"],
                }),
                json!({"asked": false}),
            ]
        );
    }

    /// `pr babysit` with no `--model` and no `--stop` is refused — naming
    /// the flag — the same way `pr review` is (babysitting-a-request-by-hand).
    #[tokio::test]
    async fn pr_babysit_with_no_model_and_no_stop_is_refused() {
        let repo = crate::commands::fixtures::repository("repo-1", "/work/widgets", "main");
        let app = repo_router(repo);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let err = run(
            &client,
            PrCommand::Babysit {
                again: false,
                repo: "repo-1".into(),
                number: 42,
                model: None,
                effort: None,
                skills: Vec::new(),
                attach: false,
                stop: false,
            },
            Format::Json,
        )
        .await
        .unwrap_err();
        server.abort();

        assert!(err.to_string().contains("--model"), "{err}");
    }

    /// A minimal row of `GET /v1/sessions`'s page: the poll reads only the
    /// id off it.
    fn session_row(id: &str) -> ariadne_api::sessions::SessionEntryDto {
        ariadne_api::sessions::SessionEntryDto {
            id: id.into(),
            agent_id: "stub".into(),
            title: None,
            goal_id: None,
            task_id: None,
            seat: None,
            task_agent_id: None,
            step: None,
            model: None,
            effort: None,
            internal_session_id: None,
            working_directory: None,
            status: None,
            attention_reason: None,
            attention_since: None,
            last_activity_at: None,
            usage: None,
            context_used: None,
            context_size: None,
            created_at: None,
            ended_at: None,
            pull_request_id: None,
            host: "local".into(),
            host_daemon_id: String::new(),
        }
    }

    #[derive(Clone)]
    struct SessionsStub {
        calls: Calls,
        /// How many pages were answered so far: the first answers empty, as
        /// a daemon whose only row is the session `--stop` just ended would
        /// — once the query asks for live sessions alone, never `all` — and
        /// a later one answers the row the scheduler started once it caught
        /// up.
        answered: Arc<Mutex<u32>>,
    }

    async fn stubbed_sessions(
        State(stub): State<SessionsStub>,
        request: Request,
    ) -> axum::response::Response {
        let uri = request.uri().to_string();
        stub.calls
            .lock()
            .unwrap()
            .push(("GET".into(), uri.clone(), serde_json::Value::Null));
        assert!(
            !uri.contains("all="),
            "the attach poll must ask for live sessions alone, never every one: {uri}"
        );
        let mut answered = stub.answered.lock().unwrap();
        *answered += 1;
        let sessions = if *answered < 2 {
            Vec::new()
        } else {
            vec![session_row("01LIVE")]
        };
        let total = sessions.len();
        axum::Json(SessionPageDto {
            sessions,
            next_cursor: None,
            total,
            unreachable_hosts: Vec::new(),
        })
        .into_response()
    }

    /// `--attach` polls past an empty page — the ended session a `--stop`
    /// just took down must not answer it, which the query's own shape
    /// (rather than this stub) is what keeps out — and attaches to the live
    /// one the scheduler starts once it catches up.
    #[tokio::test]
    async fn pr_review_attach_waits_past_an_empty_page_for_the_live_session() {
        let calls: Calls = Arc::default();
        let stub = SessionsStub {
            calls: calls.clone(),
            answered: Arc::default(),
        };
        let app = Router::new()
            .route("/v1/sessions", get(stubbed_sessions))
            .with_state(stub);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let id = poll_review_session(
            &client,
            "01PR",
            ariadne_core::Seat::Reviewer,
            // The poll ends on the live session. The bound only stops a hang.
            Duration::from_secs(30),
            Duration::from_millis(5),
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(id, "01LIVE");
        assert!(
            calls.lock().unwrap().len() >= 2,
            "the empty page must be polled past rather than answered as the live session"
        );
    }

    /// `pr review --attach` and `pr babysit --attach` each open their own
    /// seat's console, never the other's, on a row that carries both at
    /// once (babysitting-a-request-by-hand, "Keeper seat"): the poll sends
    /// `seat=` and a stub that actually filters by it answers each with its own
    /// session alone.
    #[tokio::test]
    async fn attach_opens_the_session_of_its_own_seat_and_not_the_others() {
        async fn seated_sessions(
            Query(params): Query<std::collections::HashMap<String, String>>,
        ) -> axum::Json<SessionPageDto> {
            let seat = params.get("seat").map(String::as_str);
            let sessions = match seat {
                Some("reviewer") => vec![session_row("01REV")],
                Some("keeper") => vec![session_row("01KEEP")],
                _ => vec![session_row("01REV"), session_row("01KEEP")],
            };
            let total = sessions.len();
            axum::Json(SessionPageDto {
                sessions,
                next_cursor: None,
                total,
                unreachable_hosts: Vec::new(),
            })
        }
        let app = Router::new().route("/v1/sessions", get(seated_sessions));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let reviewer = wait_for_review_session(&client, "01PR").await.unwrap();
        let keeper = wait_for_keeper_session(&client, "01PR").await.unwrap();
        server.abort();

        assert_eq!(reviewer, "01REV", "pr review --attach opens its own seat");
        assert_eq!(keeper, "01KEEP", "pr babysit --attach opens its own seat");
    }

    #[derive(Clone)]
    struct RepoState(Arc<RepositoryDto>);

    async fn repo_list(State(RepoState(repo)): State<RepoState>) -> axum::Json<Vec<RepositoryDto>> {
        axum::Json(vec![(*repo).clone()])
    }

    async fn repo_detail(State(RepoState(repo)): State<RepoState>) -> axum::Json<RepositoryDto> {
        axum::Json((*repo).clone())
    }

    /// `GET /v1/repositories` for `resolve::id`, and `GET
    /// /v1/repositories/repo-1` for the pin `pr review` falls back to.
    fn repo_router(repo: RepositoryDto) -> Router {
        Router::new()
            .route("/v1/repositories", get(repo_list))
            .route("/v1/repositories/repo-1", get(repo_detail))
            .with_state(RepoState(Arc::new(repo)))
    }

    /// `pr inspect` prints its fields in a fixed reading order, each key
    /// lowercase space-separated words, the body last after a `---` line —
    /// the way `goal inspect` prints its description.
    #[test]
    fn pr_inspect_prints_readable_keys_in_order_with_the_body_last() {
        let mut pull: PullRequestDto = serde_json::from_value(row()).unwrap();
        pull.session_id = Some("01SESS".into());
        pull.review_asked = true;
        pull.review_model = Some("stub:review-model".into());
        pull.review_skills = vec!["code-review".into()];
        pull.babysit_asked = true;
        pull.babysit_model = Some("stub:babysit-model".into());
        pull.babysit_skills = vec!["coding".into()];
        pull.body = "What this changes.".into();

        let rows = inspect_rows(&pull);
        let keys: Vec<&str> = rows.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            [
                "number",
                "title",
                "repository",
                "author",
                "state",
                "draft",
                "branches",
                "head",
                "checks",
                "review decision",
                "unanswered comments",
                "ariadne review",
                "review task",
                "review model",
                "review skills",
                "ariadne babysit",
                "babysit task",
                "babysit model",
                "babysit skills",
                "session",
                "kept by",
                "url",
                "opened",
                "updated",
                "body",
            ]
        );
        for key in &keys {
            assert!(!key.contains('_'), "{key} is not lowercase words");
        }

        let block = crate::output::kv_block(&rows, &crate::output::View::plain());
        assert!(block.contains("---"), "{block}");
        assert!(block.trim_end().ends_with("What this changes."), "{block}");
    }

    /// `pr ls` keeps its existing columns and adds the branches (`head →
    /// base`) and the request's session.
    #[test]
    fn pr_ls_shows_the_branches_and_session_columns() {
        let mut pull: PullRequestDto = serde_json::from_value(row()).unwrap();
        pull.session_id = Some("01SESS".into());

        let cells = ls_row(&pull);
        let at = |header: &str| COLUMNS.iter().position(|c| c.header == header).unwrap();
        assert_eq!(cells[at("branches")], "fix → main");
        assert_eq!(cells[at("session")], "01SESS");
    }

    /// The `ariadne` column names every way Ariadne works a request: a
    /// task's own keeping beats everything else, a review and a keeper
    /// session asked by hand on the same row both show, and nothing shows
    /// a dash (workflows, reviewing-a-request, babysitting-a-request-by-hand).
    #[test]
    fn pr_ls_names_babysitting_beside_a_review_in_the_ariadne_column() {
        let mut pull: PullRequestDto = serde_json::from_value(row()).unwrap();
        assert_eq!(ariadne_label(&pull), "-", "untracked, nothing to show");

        pull.id = Some("01pr".into());
        pull.role = "author".into();
        pull.babysit_asked = true;
        assert_eq!(ariadne_label(&pull), "babysits");

        pull.review_asked = true;
        assert_eq!(ariadne_label(&pull), "reviews, babysits");

        pull.babysit_asked = false;
        assert_eq!(ariadne_label(&pull), "reviews");

        pull.origin_task_id = Some("01task".into());
        assert_eq!(
            ariadne_label(&pull),
            "keeps",
            "a task's own keeping wins over every other label"
        );
    }
}
