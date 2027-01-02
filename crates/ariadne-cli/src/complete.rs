//! Dynamic shell-completion candidates.
//!
//! Invoked by the completion shim (`COMPLETE=zsh ariadne`) on TAB. Fail-safe
//! throughout: a daemon that is down or slow leaves the shell with no
//! candidates, never an error — and no runtime exists yet, so the lookups
//! block on one of their own.
//!
//! Candidates are verb-aware: what `task retry` offers is not what `task
//! cancel` offers, because the one thing a completion must not do is propose
//! an id the command is about to refuse. Where the daemon filters by status
//! itself the query says so; where it takes one status and the verb wants
//! several, the narrowing happens here.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::OnceLock;
use std::time::Duration;

use clap_complete::engine::CompletionCandidate;
use serde_json::Value;

use ariadne_api::tasks::TaskListQuery;
use ariadne_client::{Client, endpoint};
use ariadne_core::models::agent_of;
use ariadne_core::{SessionStatus, TaskStatus};

/// Completion must be snappy: local unix socket, hard budget for the whole
/// invocation however many endpoints it reads.
const BUDGET: Duration = Duration::from_millis(800);

/// The exception, for the model catalog alone. `GET /v1/models` can take
/// longer than the rest — and it is paid at most once per [`MODELS_TTL`],
/// because what comes back is written to disk.
const CATALOG_BUDGET: Duration = Duration::from_secs(5);

/// How long a written model catalog answers `--model` on its own. Models move
/// when an agent is upgraded or a provider key appears, which is rare
/// next to how often TAB is pressed, so a quarter of an hour of staleness
/// buys every press but the first an instant answer.
const MODELS_TTL: Duration = Duration::from_secs(900);

/// The one runtime this process gets. Completion functions are called by
/// clap, several of them on a single invocation for a single argument, and
/// each was building — and dropping — a runtime of its own.
fn runtime() -> Option<&'static tokio::runtime::Runtime> {
    static RUNTIME: OnceLock<Option<tokio::runtime::Runtime>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()
        })
        .as_ref()
}

/// One round of daemon lookups, under the completion budget. `None` is "ask
/// the shell to show nothing": no runtime, or an answer that did not arrive
/// in time.
fn round<T>(work: impl Future<Output = T>) -> Option<T> {
    round_within(BUDGET, work)
}

fn round_within<T>(budget: Duration, work: impl Future<Output = T>) -> Option<T> {
    let rt = runtime()?;
    rt.block_on(async {
        match tokio::time::timeout(budget, work).await {
            Ok(value) => Some(value),
            Err(_) => {
                debug("timed out", &budget);
                None
            }
        }
    })
}

fn debug(what: &str, detail: &impl std::fmt::Debug) {
    if std::env::var_os("ARIADNE_COMPLETE_DEBUG").is_some() {
        eprintln!("complete: {what}: {detail:?}");
    }
}

/// One JSON document from the daemon, or nothing at all.
async fn get(client: &Client, path: &str) -> Option<Value> {
    match client.get_json::<Value>(path).await {
        Ok(value) => Some(value),
        Err(e) => {
            debug(path, &e);
            None
        }
    }
}

/// The value a flag has on the command line being completed, the last one
/// typed, as `--flag VALUE` or `--flag=VALUE`.
fn flag_value(words: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    let mut found = None;
    let mut iter = words.iter();
    while let Some(word) = iter.next() {
        if word == flag {
            found = iter.next().cloned();
        } else if let Some(value) = word.strip_prefix(&prefix) {
            found = Some(value.to_owned());
        }
    }
    found
}

/// The daemon `--endpoint` names on the command line, else the ambient one.
fn typed_client(words: &[String]) -> Client {
    Client::resolve(flag_value(words, "--endpoint").as_deref(), None)
}

/// The registry of the daemon the command line addresses.
async fn registry(client: &Client) -> Vec<Value> {
    rows(get(client, "/v1/hosts").await)
}

/// The daemons an ID lookup reads: the one `--host NAME` names, every ready
/// host for `all`, else the daemon the command line addresses. A name the
/// registry does not know, or a host that is not ready, reads nothing.
async fn targets(words: &[String]) -> Vec<Client> {
    let local = typed_client(words);
    let Some(host) = flag_value(words, "--host") else {
        return vec![local];
    };
    let hosts = registry(&local).await;
    let reach = |row: &Value| -> Option<Client> {
        if s(row, "status") != "ready" {
            return None;
        }
        if s(row, "name") == "local" {
            return Some(Client::resolve(
                flag_value(words, "--endpoint").as_deref(),
                None,
            ));
        }
        let endpoint = row.get("endpoint")?.as_str()?;
        Some(Client::resolve(Some(endpoint), None))
    };
    match host.as_str() {
        "all" => hosts.iter().filter_map(reach).collect(),
        // With no registry answer, `local` is still this daemon.
        "local" if hosts.is_empty() => vec![local],
        name => hosts
            .iter()
            .find(|row| s(row, "name") == name)
            .and_then(reach)
            .into_iter()
            .collect(),
    }
}

/// `work` for each daemon the command line selects, all at once under one
/// shared budget. A host that misses the deadline adds nothing; the hosts that
/// answered in time keep their results.
fn per_host<T, Fut>(work: impl Fn(Client) -> Fut) -> Vec<T>
where
    Fut: Future<Output = T>,
{
    let words: Vec<String> = std::env::args().collect();
    let Some(rt) = runtime() else {
        return Vec::new();
    };
    rt.block_on(async {
        let deadline = tokio::time::Instant::now() + BUDGET;
        let Ok(clients) = tokio::time::timeout_at(deadline, targets(&words)).await else {
            debug("timed out", &BUDGET);
            return Vec::new();
        };
        let runs = clients.into_iter().map(|client| {
            let run = work(client);
            async move { tokio::time::timeout_at(deadline, run).await.ok() }
        });
        futures_util::future::join_all(runs)
            .await
            .into_iter()
            .flatten()
            .collect()
    })
}

/// One JSON document per host the command line selects, fetched together.
fn fetch_values(path: &str) -> Vec<Value> {
    per_host(|client| async move { get(&client, path).await })
        .into_iter()
        .flatten()
        .collect()
}

/// One JSON document from the daemon, or nothing at all.
fn fetch_value(path: &str) -> Option<Value> {
    fetch_values(path).into_iter().next()
}

/// A JSON list from each selected host; anything else is no candidates.
fn fetch(path: &str) -> Vec<Value> {
    fetch_values(path)
        .into_iter()
        .flat_map(|value| rows(Some(value)))
        .collect()
}

fn rows(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

/// The status a row is in, in the daemon's own spelling. A row whose status
/// does not parse is left out of every filter rather than guessed at.
fn status<T: FromStr>(row: &Value) -> Option<T> {
    s(row, "status").parse().ok()
}

fn candidate(value: &str, help: String) -> CompletionCandidate {
    CompletionCandidate::new(value).help(Some(help.into()))
}

/// Rows as candidates on their ids, newest first: ids are ULIDs and the
/// daemon lists them oldest first, so newest-first is that list reversed.
fn ids(rows: &[Value], help: impl Fn(&Value) -> String) -> Vec<CompletionCandidate> {
    rows.iter()
        .rev()
        .map(|row| candidate(s(row, "id"), help(row)))
        .collect()
}

/// Every row of `path` that `keep` accepts, newest first, on its id.
fn by_id(
    path: &str,
    keep: fn(&Value) -> bool,
    help: impl Fn(&Value) -> String,
) -> Vec<CompletionCandidate> {
    let rows: Vec<Value> = fetch(path).into_iter().filter(keep).collect();
    ids(&rows, help)
}

fn anything(_: &Value) -> bool {
    true
}

/// Event kinds accepted by transcript filtering, including live-only kinds.
pub(crate) fn transcript_kinds() -> Vec<CompletionCandidate> {
    crate::commands::transcript::STEP_KINDS
        .into_iter()
        .map(CompletionCandidate::new)
        .collect()
}

// ---- tasks ---------------------------------------------------------------

fn task_help(t: &Value) -> String {
    format!("[{}] {}", s(t, "status"), s(t, "title"))
}

/// Every task of one daemon, oldest first, or nothing at all.
async fn all_tasks(client: &Client, status: Option<TaskStatus>) -> Vec<Value> {
    let query = TaskListQuery {
        status,
        ..TaskListQuery::default()
    };
    client.all_tasks(&query).await.unwrap_or_else(|e| {
        debug("/v1/tasks", &e);
        Vec::new()
    })
}

/// The tasks of each selected host that `keep` accepts, newest first.
fn tasks_by_id(status: Option<TaskStatus>, keep: fn(&Value) -> bool) -> Vec<CompletionCandidate> {
    let rows: Vec<Value> = per_host(|client| async move { all_tasks(&client, status).await })
        .into_iter()
        .flatten()
        .filter(keep)
        .collect();
    ids(&rows, task_help)
}

/// Task ids, newest first (task subcommands and `--depends-on`).
pub(crate) fn task_ids() -> Vec<CompletionCandidate> {
    tasks_by_id(None, anything)
}

/// What `task retry` can act on: the failed ones, the only status it takes.
/// `GET /v1/tasks` filters by one status, and this is one.
pub(crate) fn retryable_task_ids() -> Vec<CompletionCandidate> {
    tasks_by_id(Some(TaskStatus::Failed), anything)
}

/// What `task approve` and `task send-back` can act on: the tasks that wait
/// for the approval of the user, each one in progress.
pub(crate) fn approvable_task_ids() -> Vec<CompletionCandidate> {
    tasks_by_id(Some(TaskStatus::InProgress), |row| {
        row["wait"] == "approval"
    })
}

/// What `task cancel` can act on: everything that has not already finished or
/// been cancelled. Seven statuses against a query that takes one, so the
/// narrowing is here.
pub(crate) fn cancellable_task_ids() -> Vec<CompletionCandidate> {
    tasks_by_id(None, task_is_open)
}

/// What `task rm` can act on: every task that ended, a failed one too.
pub(crate) fn deletable_task_ids() -> Vec<CompletionCandidate> {
    tasks_by_id(None, task_has_ended)
}

fn task_has_ended(row: &Value) -> bool {
    status::<TaskStatus>(row).is_some_and(|s| s.is_terminal() || s == TaskStatus::Failed)
}

fn task_is_open(row: &Value) -> bool {
    status::<TaskStatus>(row).is_some_and(|s| !s.is_terminal())
}

// ---- goals ---------------------------------------------------------------

fn goal_help(g: &Value) -> String {
    format!("[{}] {}", s(g, "status"), s(g, "title"))
}

/// Goal ids, newest first (goal subcommands and `--goal` filters).
pub(crate) fn goal_ids() -> Vec<CompletionCandidate> {
    by_id("/v1/goals", anything, goal_help)
}

/// What `goal cancel` can act on: a goal still under way. `GET /v1/goals`
/// takes as many statuses as we care to name, so the daemon does the filtering.
pub(crate) fn cancellable_goal_ids() -> Vec<CompletionCandidate> {
    by_id("/v1/goals?status=planning,active", anything, goal_help)
}

/// What `goal rm` can act on: a finished goal, the only kind it will delete.
pub(crate) fn deletable_goal_ids() -> Vec<CompletionCandidate> {
    by_id("/v1/goals?status=completed,cancelled", anything, goal_help)
}

// ---- sessions ------------------------------------------------------------

fn session_help(x: &Value) -> String {
    format!(
        "[{}] {} {}",
        s(x, "status"),
        s(x, "seat"),
        agent_of(s(x, "model"))
    )
}

fn session_rows(value: Option<Value>) -> Vec<Value> {
    value
        .and_then(|page| page.get("sessions").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn fetched_sessions() -> Vec<Value> {
    fetch_values("/v1/sessions")
        .into_iter()
        .flat_map(|page| session_rows(Some(page)))
        .collect()
}

/// Sessions arrive newest-first from their paged endpoint, unlike the older
/// entity lists that [`ids`] reverses before offering their oldest-first rows.
fn session_candidates(rows: &[Value], help: impl Fn(&Value) -> String) -> Vec<CompletionCandidate> {
    rows.iter()
        .map(|row| candidate(s(row, "id"), help(row)))
        .collect()
}

/// Session ids, newest first (`session inspect`, `session logs`).
pub(crate) fn session_ids() -> Vec<CompletionCandidate> {
    session_candidates(&fetched_sessions(), session_help)
}

/// What `session kill` can act on: a session with an agent process to kill.
/// Three statuses are live against a query that takes one, so the narrowing
/// is here.
pub(crate) fn live_session_ids() -> Vec<CompletionCandidate> {
    session_candidates(
        &fetched_sessions()
            .into_iter()
            .filter(session_is_live)
            .collect::<Vec<_>>(),
        session_help,
    )
}

/// What `session resume` can act on: a session that has ended, which is what
/// it revives.
pub(crate) fn ended_session_ids() -> Vec<CompletionCandidate> {
    session_candidates(
        &fetched_sessions()
            .into_iter()
            .filter(session_has_ended)
            .collect::<Vec<_>>(),
        session_help,
    )
}

fn session_is_live(row: &Value) -> bool {
    status::<SessionStatus>(row).is_some_and(|s| s.is_live())
}

fn session_has_ended(row: &Value) -> bool {
    status::<SessionStatus>(row).is_some_and(|s| !s.is_live())
}

/// Session, task and goal ids (top-level `ariadne attach`), live sessions
/// first: attaching wants a console that is live, and the rest of the list is
/// there because a task or goal id attaches to the session of its seat.
///
/// The three lists are read together on one round rather than one after
/// another, so the budget covers the lot.
pub(crate) fn attach_ids() -> Vec<CompletionCandidate> {
    let (mut sessions, mut tasks, mut goals) = (Vec::new(), Vec::new(), Vec::new());
    let hosts = per_host(|client| async move {
        tokio::join!(
            get(&client, "/v1/sessions"),
            all_tasks(&client, None),
            get(&client, "/v1/goals"),
        )
    });
    for (s, t, g) in hosts {
        sessions.extend(session_rows(s));
        tasks.extend(t);
        goals.extend(rows(g));
    }
    attach_order(sessions, tasks, goals)
}

/// Live sessions, then tasks and goals, then the sessions that have ended —
/// each list newest first.
fn attach_order(
    sessions: Vec<Value>,
    tasks: Vec<Value>,
    goals: Vec<Value>,
) -> Vec<CompletionCandidate> {
    let (live, ended): (Vec<Value>, Vec<Value>) = sessions.into_iter().partition(session_is_live);
    let mut out = session_candidates(&live, session_help);
    out.extend(ids(&tasks, task_help));
    out.extend(ids(&goals, goal_help));
    out.extend(session_candidates(&ended, session_help));
    out
}

// ---- skills, repositories ------------------------------------------------

/// Skill names, with the line each one says about itself as the help.
///
/// The summary is what tells a reader which skill they want: an agent is its
/// skills, so a bare list of names would leave the choice to guesswork.
pub(crate) fn skill_names() -> Vec<CompletionCandidate> {
    fetch("/v1/skills")
        .iter()
        .map(|k| candidate(s(k, "name"), s(k, "summary").to_string()))
        .collect()
}

/// Workflow names, with its columns joined as the help.
pub(crate) fn workflow_names() -> Vec<CompletionCandidate> {
    fetch("/v1/workflows")
        .iter()
        .map(|w| {
            let titles = w
                .get("steps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|step| s(step, "title"))
                .collect::<Vec<_>>()
                .join(" → ");
            candidate(s(w, "name"), titles)
        })
        .collect()
}

/// AI gateway names, with the base URL as help.
pub(crate) fn ai_gateway_names() -> Vec<CompletionCandidate> {
    fetch("/v1/ai-gateways")
        .iter()
        .map(|gateway| candidate(s(gateway, "name"), s(gateway, "base_url").to_string()))
        .collect()
}

/// Dashboard names, with the built-in state as help.
pub(crate) fn dashboard_names() -> Vec<CompletionCandidate> {
    fetch("/v1/dashboards")
        .iter()
        .map(|d| candidate(s(d, "name"), s(d, "builtin").to_string()))
        .collect()
}

/// Registered repository ids (repo subcommands, `goal create --repo`).
pub(crate) fn repo_ids() -> Vec<CompletionCandidate> {
    fetch("/v1/repositories").iter().map(repository).collect()
}

/// Repository of the goal named in `task create <goal> --repo`.
///
/// The goal id comes off the
/// command line, where the goal was named as a positional.
pub(crate) fn goal_repository() -> Vec<CompletionCandidate> {
    let words: Vec<String> = std::env::args().collect();
    let Some(goal) = goal_on_the_line(&words) else {
        return Vec::new();
    };
    fetch_value(&format!("/v1/goals/{goal}"))
        .as_ref()
        .and_then(|g| g.get("repository"))
        .map(|repo| vec![repository(repo)])
        .unwrap_or_default()
}

/// One repository as a candidate: the id, described by the checkout it stands
/// for and — when it has one — what it was registered as.
fn repository(r: &Value) -> CompletionCandidate {
    let head = format!("{} [{}]", s(r, "path"), s(r, "base_branch"));
    let help = match r.get("description").and_then(|d| d.as_str()) {
        Some(d) if !d.trim().is_empty() => format!("{head} — {d}"),
        _ => head,
    };
    candidate(s(r, "id"), help)
}

/// The goal id on a `task create` line, in whatever order its flags came.
///
/// Ids are ULIDs and no flag looks like one, but a flag's *value* can — a
/// title with an id quoted in it, a `--depends-on` task — so a word some flag
/// is eating is never the goal. What is left is the one positional `task
/// create` has, wherever on the line it ended up.
fn goal_on_the_line(words: &[String]) -> Option<String> {
    let start = words.iter().position(|w| w == "create")? + 1;
    let mut eaten = false;
    for word in &words[start..] {
        if let Some(takes_the_next) = flag(word) {
            eaten = takes_the_next;
            continue;
        }
        if !eaten && is_ulid(word) {
            return Some(word.clone());
        }
        eaten = false;
    }
    None
}

/// Whether `word` is a flag and, if it is, whether its value is the *next*
/// word rather than carried inside it: `--repo x` and `-d x` eat what follows,
/// `--repo=x` and `-dx` have already eaten theirs.
///
/// A cluster of short flags ending in one that takes a value (`-yd x`) would
/// need the parser to unpick, and reads here as a short flag carrying its own
/// value. `task create` has exactly one short flag and it takes a value, so
/// there is no cluster on the line this reads.
fn flag(word: &str) -> Option<bool> {
    if let Some(long) = word.strip_prefix("--") {
        // A bare `--` is the end-of-flags separator, not a flag.
        return (!long.is_empty()).then_some(!long.contains('='));
    }
    let short = word.strip_prefix('-')?;
    // A bare `-` is a value like any other.
    (!short.is_empty()).then_some(short.len() == 1)
}

/// How every id in Ariadne is spelled: a 26-character ULID.
fn is_ulid(word: &str) -> bool {
    word.len() == 26 && word.chars().all(|c| c.is_ascii_alphanumeric())
}

// ---- agents, prompts -----------------------------------------------------

/// The installed and configured agents, for `ariadne agent update <agent>` and every
/// `--agent` — the places an agent is named on its own, since what an agent
/// *runs on* is chosen as a whole model (`--model`). In registry order, each
/// with what discovery made of it.
pub(crate) fn agent_ids() -> Vec<CompletionCandidate> {
    agents(|agent| s(agent, "status") != "not_installed")
}

/// The agents that `ariadne agent install` takes.
pub(crate) fn available_agents() -> Vec<CompletionCandidate> {
    agents(|agent| s(agent, "status") == "not_installed")
}

/// The agents that `ariadne agent uninstall` takes.
pub(crate) fn installed_agents() -> Vec<CompletionCandidate> {
    agents(|agent| agent["install"].is_object())
}

/// The agents that `ariadne agent upgrade` takes.
pub(crate) fn outdated_agents() -> Vec<CompletionCandidate> {
    agents(|agent| agent["upgrade_version"].is_string())
}

fn agents(wanted: impl Fn(&Value) -> bool) -> Vec<CompletionCandidate> {
    fetch("/v1/acp-agents")
        .iter()
        .filter(|agent| wanted(agent))
        .map(|agent| candidate(s(agent, "id"), s(agent, "status").to_string()))
        .collect()
}

// ---- models --------------------------------------------------------------

/// Model candidates for `--model`: everything an agent can be pinned to, in
/// the one spelling that pins it — `<agent>:<model>`. No bare agent and no
/// `default`: a model is required, so neither pins anything.
///
/// The catalog is the daemon's (`GET /v1/models`, the list the UI offers),
/// kept on disk so that pressing TAB again costs nothing and so that a daemon
/// which is down still completes with what it last said. A machine that has
/// never reached one completes nothing: the catalog is what discovery found.
pub(crate) fn models() -> Vec<CompletionCandidate> {
    model_catalog()
        .map(|catalog| catalog.iter().map(model_candidate).collect())
        .unwrap_or_default()
}

/// Effort candidates for `--effort`: every effort the catalog knows, once
/// each, cheapest first, described by what it buys.
///
/// Which of them a given model takes is the model's own business, and clap
/// cannot see the `--model` sitting on the same line — so the union is what
/// there is to offer, and the daemon refuses one that does not belong to the
/// model it is written beside.
///
/// Each entry lists its own efforts cheapest → deepest, and the lists agree
/// wherever they overlap, so they are merged rather than concatenated: what
/// comes out reads from cheapest to deepest across every agent.
pub(crate) fn efforts() -> Vec<CompletionCandidate> {
    let catalog = model_catalog().unwrap_or_default();
    let known = catalog.iter().map(catalog_efforts).collect();
    let entries = catalog_effort_entries(&catalog);
    merged(known)
        .into_iter()
        .map(|id| match effort_help(&id, &entries) {
            Some(help) => candidate(&id, help),
            None => CompletionCandidate::new(id),
        })
        .collect()
}

/// One effort as one agent describes it: which agent, the effort's own id,
/// and what it buys where that agent has written one.
struct EffortEntry {
    agent: String,
    id: String,
    description: Option<String>,
}

/// Every effort of every model in a fetched catalog, in the order the
/// catalog lists them — the order [`effort_help`] reads "the first entry
/// that lists it" in.
fn catalog_effort_entries(catalog: &[Value]) -> Vec<EffortEntry> {
    catalog
        .iter()
        .flat_map(|m| {
            let agent = s(m, "agent_id").to_string();
            m.get("efforts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(move |e| EffortEntry {
                    agent: agent.clone(),
                    id: s(e, "id").to_string(),
                    description: e
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                })
        })
        .collect()
}

/// What `--effort <id>` is described as: the description every agent that
/// takes it agrees on, when they agree — an effort need not mean the same
/// thing on two agents — or, where two agents write different words for it,
/// each named beside its own: `low — claude-agent-acp: …; codex-acp: …`.
///
/// `None` where nothing that lists this effort has written a description for
/// it at all.
fn effort_help(id: &str, entries: &[EffortEntry]) -> Option<String> {
    let mut described: Vec<(&str, &str)> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for e in entries {
        if e.id != id || seen.contains(&e.agent.as_str()) {
            continue;
        }
        seen.push(&e.agent);
        if let Some(d) = &e.description {
            described.push((&e.agent, d.as_str()));
        }
    }
    match described.as_slice() {
        [] => None,
        [(_, d)] => Some((*d).to_string()),
        many if many.windows(2).all(|w| w[0].1 == w[1].1) => Some(many[0].1.to_string()),
        many => Some(
            many.iter()
                .map(|(agent, d)| format!("{agent}: {d}"))
                .collect::<Vec<_>>()
                .join("; "),
        ),
    }
}

/// The same, plus the word an update writes to run the model at whatever its
/// agent runs it at: `task update --effort` and `profile update --effort`.
pub(crate) fn efforts_or_default() -> Vec<CompletionCandidate> {
    let mut out = efforts();
    out.push(
        CompletionCandidate::new(crate::commands::DEFAULT).help(Some(
            "pin no effort: whatever the agent reasons it at".into(),
        )),
    );
    out
}

/// The efforts one catalog entry lists, in the order it lists them — the id
/// of each, which is the word `--effort` takes; what the entry says about it
/// is for a picker with room to show it.
fn catalog_efforts(m: &Value) -> Vec<String> {
    m.get("efforts")
        .and_then(Value::as_array)
        .map(|efforts| {
            efforts
                .iter()
                .filter_map(|e| e.get("id").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Several cheapest-first lists as one, each effort once and in an order that
/// keeps every list's own.
///
/// An effort nothing has offered yet is held back until the next one that has
/// been, and goes in just before it — which is what puts one agent's
/// `minimal` at the head of a list that already starts at `low`. A run with nothing after
/// it is deeper than everything so far, and goes at the end; so does a list
/// that shares no effort at all with what is there, since nothing says where
/// else it would sit.
fn merged(lists: Vec<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for list in lists {
        // The run of efforts read since the last one already offered, waiting
        // for the one that says where they belong.
        let mut pending: Vec<String> = Vec::new();
        // Where this list has read up to, in `out`'s own positions.
        let mut at = 0;
        for effort in list {
            match out.iter().position(|known| *known == effort) {
                Some(seen) if seen >= at => {
                    at = seen + pending.len() + 1;
                    out.splice(seen..seen, pending.drain(..));
                }
                Some(_) => {}
                None if pending.contains(&effort) => {}
                None => pending.push(effort),
            }
        }
        out.extend(pending);
    }
    out
}

/// The catalog: from disk while what is there is recent, then from the
/// daemon, then from disk at any age — telling "no daemon" from "a daemon
/// with no models" so only the former reaches back for a stale answer.
fn model_catalog() -> Option<Vec<Value>> {
    if let Some(fresh) = cached_models(Some(MODELS_TTL)) {
        return Some(fresh);
    }
    let fetched = round_within(CATALOG_BUDGET, async {
        get(
            &typed_client(&std::env::args().collect::<Vec<_>>()),
            "/v1/models",
        )
        .await
    })
    .flatten();
    match fetched {
        Some(Value::Array(models)) => {
            store_models(&models);
            Some(models)
        }
        _ => cached_models(None),
    }
}

/// Where the catalog is kept: under the ariadne home, which is what the
/// daemon it came from is addressed by.
fn models_cache() -> Option<PathBuf> {
    Some(endpoint::home(None)?.join("cache").join("models.json"))
}

/// The catalog as last written, when it is no older than `max_age` — `None`
/// for "any age", which is what completes while the daemon is down.
fn cached_models(max_age: Option<Duration>) -> Option<Vec<Value>> {
    let path = models_cache()?;
    if let Some(ttl) = max_age {
        let age = std::fs::metadata(&path)
            .ok()?
            .modified()
            .ok()?
            .elapsed()
            .ok()?;
        if age > ttl {
            return None;
        }
    }
    match serde_json::from_slice(&std::fs::read(&path).ok()?).ok()? {
        Value::Array(models) if current_shape(&models) => Some(models),
        _ => None,
    }
}

/// Whether a written catalog is one this version can read: efforts used to be
/// bare words and are now objects, and a cache left by an older CLI is worth
/// no more than no cache at all — it is refetched rather than half-read.
fn current_shape(models: &[Value]) -> bool {
    models.iter().all(|m| match m.get("efforts") {
        Some(Value::Array(efforts)) => efforts.iter().all(Value::is_object),
        Some(_) => false,
        None => true,
    })
}

/// Write the catalog back, best-effort: a completion that cannot write its
/// cache is still a completion. Through a temporary file of its own, so a TAB
/// pressed mid-write reads the previous catalog rather than half of this one.
fn store_models(models: &[Value]) {
    let Some(path) = models_cache() else { return };
    let Some(dir) = path.parent().map(Path::to_path_buf) else {
        return;
    };
    let tmp = dir.join(format!("models.json.{}", std::process::id()));
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| serde_json::to_vec(models).map_err(std::io::Error::other))
        .and_then(|bytes| std::fs::write(&tmp, bytes))
        .and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(e) = written {
        debug("caching the model catalog", &e);
        let _ = std::fs::remove_file(&tmp);
    }
}

fn model_candidate(m: &Value) -> CompletionCandidate {
    candidate(s(m, "id"), model_help(m).to_string())
}

/// A `--model` candidate's help: the one line its agent gave about the model,
/// or the agent's id where it gave none.
fn model_help(m: &Value) -> &str {
    m.get("description")
        .and_then(Value::as_str)
        .unwrap_or_else(|| s(m, "agent_id"))
}

/// Configured hosts plus the fan-out selector, from the registry of the daemon
/// `--endpoint` names. A daemon that does not answer, or a registry without
/// `local`, still offers `local` and `all`.
pub(crate) fn host_names() -> Vec<CompletionCandidate> {
    let words: Vec<String> = std::env::args().collect();
    let hosts = round(async { registry(&typed_client(&words)).await }).unwrap_or_default();
    host_candidates(&hosts)
}

fn host_candidates(hosts: &[Value]) -> Vec<CompletionCandidate> {
    let mut names = target_candidates(hosts);
    names.push(CompletionCandidate::new("all"));
    names
}

/// What `task move --to` takes: `local` and each configured host, never the
/// `all` fan-out selector, which only reads may use.
pub(crate) fn target_host_names() -> Vec<CompletionCandidate> {
    let words: Vec<String> = std::env::args().collect();
    let hosts = round(async { registry(&typed_client(&words)).await }).unwrap_or_default();
    target_candidates(&hosts)
}

fn target_candidates(hosts: &[Value]) -> Vec<CompletionCandidate> {
    let mut names = Vec::new();
    if !hosts.iter().any(|host| s(host, "name") == "local") {
        names.push(candidate("local", "this daemon".into()));
    }
    names.extend(
        hosts
            .iter()
            .map(|host| candidate(s(host, "name"), s(host, "status").into())),
    );
    names
}

/// What `host edit` takes: each host, `local` too, since its colour is editable.
pub(crate) fn editable_hosts() -> Vec<CompletionCandidate> {
    editable_candidates(&fetch("/v1/hosts"))
}

fn editable_candidates(hosts: &[Value]) -> Vec<CompletionCandidate> {
    hosts
        .iter()
        .map(|host| candidate(s(host, "name"), s(host, "status").into()))
        .collect()
}

/// What `host rm` takes: each named host. Never `local`.
pub(crate) fn removable_hosts() -> Vec<CompletionCandidate> {
    removable_candidates(&fetch("/v1/hosts"))
}

fn removable_candidates(hosts: &[Value]) -> Vec<CompletionCandidate> {
    hosts
        .iter()
        .filter(|host| s(host, "name") != "local")
        .map(|host| candidate(s(host, "name"), s(host, "status").into()))
        .collect()
}

/// What `host reconnect` takes: each named host, and `all`. Never `local`.
pub(crate) fn reconnect_hosts() -> Vec<CompletionCandidate> {
    reconnect_candidates(&fetch("/v1/hosts"))
}

fn reconnect_candidates(hosts: &[Value]) -> Vec<CompletionCandidate> {
    let mut names = vec![CompletionCandidate::new("all")];
    names.extend(
        hosts
            .iter()
            .filter(|host| s(host, "name") != "local")
            .map(|host| candidate(s(host, "name"), s(host, "status").into())),
    );
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn task(id: &str, status: &str) -> Value {
        json!({"id": id, "status": status, "title": "a task"})
    }

    fn session(id: &str, status: &str) -> Value {
        json!({"id": id, "status": status, "seat": "author", "model": "codex-acp:o3"})
    }

    fn goal(id: &str, status: &str) -> Value {
        json!({"id": id, "status": status, "title": "a goal"})
    }

    fn kept(rows: &[Value], keep: fn(&Value) -> bool) -> Vec<&str> {
        rows.iter()
            .filter(|r| keep(r))
            .map(|r| s(r, "id"))
            .collect()
    }

    fn offered(candidates: &[CompletionCandidate]) -> Vec<String> {
        candidates
            .iter()
            .map(|c| c.get_value().to_string_lossy().into_owned())
            .collect()
    }

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|w| (*w).to_string()).collect()
    }

    /// Transcript filtering completes both stored blocks and live-only
    /// updates, so a follow can select either vocabulary without memorizing it.
    #[test]
    fn transcript_filtering_offers_stored_and_live_event_kinds() {
        let kinds = offered(&transcript_kinds());
        for kind in ["message", "tool_call", "permission", "error"] {
            assert!(kinds.iter().any(|candidate| candidate == kind), "{kinds:?}");
        }
    }

    /// `task cancel` refuses a task that has already ended, so completion
    /// never proposes one — and offers everything else, mid-flight or not.
    #[test]
    fn cancelling_a_task_offers_only_the_ones_still_going() {
        let rows = [
            task("01PENDING", "pending"),
            task("01WORKING", "in_progress"),
            task("01FAILED", "failed"),
            task("01MERGED", "finished"),
            task("01CANCELLED", "cancelled"),
            task("01NONSENSE", "integrating"),
        ];
        assert_eq!(
            kept(&rows, task_is_open),
            ["01PENDING", "01WORKING", "01FAILED"],
            "a finished or cancelled task is done with, and a status we cannot \
             read is not guessed at"
        );
    }

    /// The two halves of a session's life, and each verb gets its own:
    /// `session kill` has an agent process to kill, `session resume` has one
    /// to bring back.
    #[test]
    fn killing_and_resuming_a_session_split_the_list_between_them() {
        let rows = [
            session("01STARTING", "starting"),
            session("01RUNNING", "running"),
            session("01IDLE", "idle"),
            session("01EXITED", "exited"),
            session("01FAILED", "failed"),
            session("01NONSENSE", "sleeping"),
        ];
        assert_eq!(
            kept(&rows, session_is_live),
            ["01STARTING", "01RUNNING", "01IDLE"]
        );
        assert_eq!(kept(&rows, session_has_ended), ["01EXITED", "01FAILED"]);
    }

    /// Every model lists its efforts cheapest → deepest and the lists agree
    /// wherever they overlap, so the union reads the same way: an effort one
    /// list has and another has not lands where its own list puts it, never
    /// appended after the rest.
    #[test]
    fn the_efforts_of_the_catalog_merge_into_one_cheapest_first_list() {
        assert_eq!(
            merged(vec![
                words(&["low", "medium", "high", "xhigh", "max"]),
                words(&["minimal", "low", "medium", "high", "xhigh", "max", "ultra"]),
                words(&["low", "medium", "high", "max"]),
                Vec::new(),
            ]),
            words(&["minimal", "low", "medium", "high", "xhigh", "max", "ultra"]),
            "each effort once, and `minimal` before the `low` it is cheaper than"
        );
        // A model with no effort control contributes nothing, and one whose
        // efforts are its own variant names contributes those.
        assert_eq!(
            merged(vec![
                Vec::new(),
                words(&["low", "high"]),
                words(&["gpt-5-codex-low", "gpt-5-codex-high"]),
            ]),
            words(&["low", "high", "gpt-5-codex-low", "gpt-5-codex-high"])
        );
        assert_eq!(merged(Vec::new()), Vec::<String>::new());
    }

    /// The catalog's own answer is read as it comes, and an entry that lists
    /// no efforts — a model with no effort control, or a daemon too old to
    /// say — contributes nothing rather than breaking the list.
    #[test]
    fn an_entry_offers_the_efforts_it_lists_and_no_others() {
        assert_eq!(
            catalog_efforts(&json!({"id": "codex-acp:gpt-5.6-sol", "efforts": [
                {"id": "low", "description": "lighter reasoning", "default": false},
                {"id": "high", "description": "greater depth", "default": true},
            ]})),
            words(&["low", "high"])
        );
        assert_eq!(
            catalog_efforts(&json!({"id": "claude-agent-acp:claude-haiku-4-5", "efforts": []})),
            Vec::<String>::new()
        );
        assert_eq!(
            catalog_efforts(&json!({"id": "claude-agent-acp:claude-opus-5"})),
            Vec::<String>::new()
        );
    }

    /// A `--model` candidate's help is what its agent said about the model,
    /// or the agent's id where it said nothing.
    #[test]
    fn a_models_help_is_its_description_or_its_agent() {
        assert_eq!(
            model_help(
                &json!({"agent_id": "codex-acp", "description": "deepest reasoning there is"})
            ),
            "deepest reasoning there is"
        );
        assert_eq!(
            model_help(&json!({"agent_id": "codex-acp", "description": null})),
            "codex-acp"
        );
    }

    /// An effort every entry that lists it agrees about is described once;
    /// one that two agents describe differently is described per agent, each
    /// named beside its own words; one nothing has described at all carries
    /// no help.
    #[test]
    fn an_effort_is_described_once_when_every_agent_agrees_and_per_agent_when_they_do_not() {
        let entries = catalog_effort_entries(
            json!([
                {"agent_id": "claude-agent-acp", "efforts": [
                    {"id": "high", "description": "greater depth"},
                    {"id": "low", "description": "lighter reasoning"},
                ]},
                {"agent_id": "codex-acp", "efforts": [
                    {"id": "high", "description": "more thinking time"},
                    {"id": "low", "description": "lighter reasoning"},
                    {"id": "minimal"},
                ]},
            ])
            .as_array()
            .expect("an array"),
        );
        assert_eq!(
            effort_help("low", &entries).as_deref(),
            Some("lighter reasoning"),
            "the two agents agree, so it is said once"
        );
        assert_eq!(
            effort_help("high", &entries).as_deref(),
            Some("claude-agent-acp: greater depth; codex-acp: more thinking time"),
            "and where they do not, each is named beside its own"
        );
        assert_eq!(
            effort_help("minimal", &entries),
            None,
            "nothing here has written what minimal buys"
        );
    }

    /// A catalog written by an older CLI spelled its efforts as bare words.
    /// It is not read at all — the daemon is asked again — rather than
    /// completing an entry with no efforts on it.
    #[test]
    fn a_catalog_of_the_old_shape_is_no_catalog() {
        let current = json!([
            {"id": "codex-acp:gpt-5.6-sol", "efforts": [{"id": "low", "default": true}]},
            {"id": "codex-acp:gpt-5.6-luna", "efforts": []},
            {"id": "claude-agent-acp:claude-fable-5"},
        ]);
        assert!(current_shape(current.as_array().expect("an array")));
        for stale in [
            json!([{"id": "codex-acp:gpt-5.6-sol", "efforts": ["low", "high"]}]),
            json!([{"id": "codex-acp:gpt-5.6-sol", "efforts": "low"}]),
        ] {
            assert!(
                !current_shape(stale.as_array().expect("an array")),
                "{stale}"
            );
        }
        assert!(current_shape(&[]), "a daemon that serves no models");
    }

    #[test]
    fn reconnect_offers_the_named_hosts_and_all_but_not_local() {
        let hosts = [
            json!({"name": "local", "status": "ready"}),
            json!({"name": "build", "status": "down"}),
        ];
        assert_eq!(offered(&reconnect_candidates(&hosts)), ["all", "build"]);
    }

    #[test]
    fn move_offers_local_and_each_host_but_not_all() {
        let hosts = [
            json!({"name": "build", "status": "ready"}),
            json!({"name": "down", "status": "down"}),
        ];
        assert_eq!(
            offered(&target_candidates(&hosts)),
            ["local", "build", "down"]
        );
        assert_eq!(
            offered(&host_candidates(&hosts)),
            ["local", "build", "down", "all"]
        );
    }

    #[test]
    fn edit_offers_every_host_and_rm_all_but_local() {
        let hosts = [
            json!({"name": "local", "status": "ready"}),
            json!({"name": "build", "status": "down"}),
        ];
        assert_eq!(offered(&editable_candidates(&hosts)), ["local", "build"]);
        assert_eq!(offered(&removable_candidates(&hosts)), ["build"]);
    }

    /// Ids are ULIDs, so the daemon's oldest-first list read backwards is
    /// newest-first — which is the one a person is completing nine times in
    /// ten.
    #[test]
    fn candidates_come_out_newest_first() {
        let rows = [task("01OLD", "finished"), task("01NEW", "failed")];
        assert_eq!(offered(&ids(&rows, task_help)), ["01NEW", "01OLD"]);
        assert_eq!(
            ids(&rows, task_help)[0].get_help().unwrap().to_string(),
            "[failed] a task",
            "the id is described by what it is, as it always was"
        );
    }

    /// `ariadne attach` takes a session, task or goal id, and only a live
    /// session has a live console: those come first, and the ones that have
    /// ended come last.
    #[test]
    fn attaching_offers_live_sessions_first_and_ended_ones_last() {
        let sessions = vec![
            session("01EXITED", "exited"),
            session("01RUNNING", "running"),
        ];
        let tasks = vec![task("01TASK", "in_progress")];
        let goals = vec![goal("01GOAL", "active")];
        assert_eq!(
            offered(&attach_order(sessions, tasks, goals)),
            ["01RUNNING", "01TASK", "01GOAL", "01EXITED"]
        );
    }

    /// The goal of a `task create` is a positional, and completion has only
    /// the raw line to find it on: whatever the flag order, and whatever a
    /// flag is carrying.
    #[test]
    fn the_goal_is_found_wherever_task_create_put_it() {
        let goal = "01J9ZQ4T7K3M8N2P5R6S7V8W9X";
        assert_eq!(goal.len(), 26, "the fixture is ULID-shaped");
        let other = "01AAAAAAAAAAAAAAAAAAAAAAAA";

        let found = |line: &[&str]| goal_on_the_line(&words(line));
        assert_eq!(
            found(&["ariadne", "task", "create", goal, "--repo"]),
            Some(goal.to_string()),
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "--title", "t", goal, "--repo"]),
            Some(goal.to_string()),
            "flags may come first",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "--title", other, goal]),
            Some(goal.to_string()),
            "an id quoted inside a title is a value, not the goal",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "--depends-on", other, goal]),
            Some(goal.to_string()),
            "and neither is the task another flag names",
        );
        assert_eq!(
            found(&[
                "ariadne",
                "task",
                "create",
                &format!("--title={other}"),
                goal
            ]),
            Some(goal.to_string()),
            "a flag that carries its own value eats nothing after it",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "-d", other, goal]),
            Some(goal.to_string()),
            "short flags take a value too",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "-done thing", goal]),
            Some(goal.to_string()),
            "and a short flag may carry that value attached, eating nothing",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", &format!("-d{other}"), goal]),
            Some(goal.to_string()),
            "even when what it carries is itself id-shaped",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "--", goal]),
            Some(goal.to_string()),
            "the end-of-flags separator is not a flag and eats nothing",
        );
        assert_eq!(
            found(&["ariadne", "task", "create", "--repo"]),
            None,
            "nothing to complete against until a goal is on the line",
        );
        assert_eq!(
            found(&["ariadne", "task", "ls"]),
            None,
            "and no goal is looked for on a line that creates nothing",
        );
    }
}
