//! `ariadne repo ...`

use anyhow::Result;
use clap::Subcommand;

use ariadne_api::repositories::{
    CreateRepositoryRequest, ForgeDto, ForgeTunnelDto, ForgeUpdate, RepositoryDto,
    UpdateRepositoryRequest,
};
use ariadne_client::Client;
use ariadne_core::{Landing, PermissionMode, SpecificationTool};
use clap::{Args, ValueEnum};
use serde_json::json;

use super::resolve::{self, Kind};
use super::{Subject, confirm};
use crate::cli::values::Spelling;
use crate::output::listing::Listing;
use crate::output::{
    Column, Format, Kv, UNCAPPED, age, col, empty_state, moment, ok_id_line, print, print_kv, view,
};

/// Columns of `repo ls`. The path is what a repository is, so it stays
/// whatever the terminal's width; the description is the first thing to go.
const LS: &[Column] = &[
    col("id", UNCAPPED).id(),
    col("title", 48).title(),
    col("age", UNCAPPED).rank(4),
    col("branch", 24).rank(3),
    col("permissions", UNCAPPED).rank(2),
    col("workflow", UNCAPPED).rank(1),
    col("landing", UNCAPPED).rank(1),
    col("specification", UNCAPPED).rank(1),
    col("forge", 40).rank(2),
    col("auto-merge", UNCAPPED).rank(2),
    col("description", 40).rank(0),
];

/// The forge integration's switch, as `--forge` spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Switch {
    On,
    Off,
}

/// The forge integration of a repository (forge-integration): the switch.
#[derive(Args, Debug, Default)]
pub(crate) struct ForgeArgs {
    /// Work with the forge the repository's remote is on: on needs `gh`
    /// signed in to its host
    #[arg(long, value_enum)]
    forge: Option<Switch>,
    /// Register a webhook for the repository (default: on); off makes it
    /// poll on its timer
    #[arg(long, value_enum)]
    webhook: Option<Switch>,
    /// Minutes between timer fetches, from 1 to 60 (default: 5)
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=60), conflicts_with = "reset_poll_interval")]
    poll_interval: Option<u32>,
    /// Go back to the default poll interval of 5 minutes
    #[arg(long)]
    reset_poll_interval: bool,
}

impl ForgeArgs {
    /// The request's `forge`, or None where no flag of it was given.
    fn update(self) -> Option<ForgeUpdate> {
        let update = ForgeUpdate {
            enabled: self.forge.map(|switch| switch == Switch::On),
            webhook: self.webhook.map(|switch| switch == Switch::On),
            poll_interval_minutes: match (self.poll_interval, self.reset_poll_interval) {
                (Some(minutes), _) => Some(Some(minutes)),
                (None, true) => Some(None),
                (None, false) => None,
            },
        };
        (update.enabled.is_some()
            || update.webhook.is_some()
            || update.poll_interval_minutes.is_some())
        .then_some(update)
    }
}

#[derive(Subcommand)]
pub(crate) enum RepoCommand {
    /// Register a repository
    Add {
        /// Enable GitHub auto-merge for task requests
        #[arg(long)]
        auto_merge: Option<bool>,
        /// Absolute path of the checkout
        path: String,
        /// Base branch tasks branch off (default: the repo's current branch)
        #[arg(long)]
        branch: Option<String>,
        /// What this repository is, in a line
        #[arg(long)]
        description: Option<String>,
        /// How its agents' ACP permission requests are answered: auto
        /// approves, ask waits for a console answer, learn remembers
        /// approvals, ai lets the AI permission model decide (default: auto)
        #[arg(long, value_parser = Spelling::<PermissionMode>::new())]
        permission_mode: Option<PermissionMode>,

        /// Run new goals through this workflow by default, where their own
        /// `goal create` line leaves `--workflow` out (default:
        /// develop-review-merge)
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::workflow_names))]
        workflow: Option<String>,
        /// Where finished work goes: a squash merge onto the base, or a
        /// request into it (default: merge)
        #[arg(long, value_enum)]
        landing: Option<Landing>,
        /// The tool of the specifications (default: openspec)
        #[arg(long, value_enum)]
        specification: Option<SpecificationTool>,
        #[command(flatten)]
        forge: ForgeArgs,
    },
    /// List repositories
    Ls,
    /// Show a repository
    Inspect {
        /// Repository id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
        id: String,
    },
    /// Update a repository
    Update {
        /// Repository id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
        id: String,
        /// New absolute path of the checkout
        #[arg(long)]
        path: Option<String>,
        /// New base branch
        #[arg(long)]
        branch: Option<String>,
        /// New description, or "" to clear it
        #[arg(long)]
        description: Option<String>,
        /// New permission mode: auto, ask, learn, or ai (the AI permission model decides)
        #[arg(long, value_parser = Spelling::<PermissionMode>::new())]
        permission_mode: Option<PermissionMode>,

        /// Enable GitHub auto-merge for task requests
        #[arg(long)]
        auto_merge: Option<bool>,

        /// New default workflow for the goals created in it from now on
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::workflow_names))]
        workflow: Option<String>,
        /// New place for finished work: a squash merge onto the base, or a
        /// request into it
        #[arg(long, value_enum)]
        landing: Option<Landing>,
        /// New tool of the specifications
        #[arg(long, value_enum)]
        specification: Option<SpecificationTool>,
        #[command(flatten)]
        forge: ForgeArgs,
    },
    /// Delete a repository
    Rm {
        /// Repository id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
        id: String,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
}

/// The first flag of `cmd` that names a setting `local` syncs to every host
/// (hosts, "Refused synced-setting commands on a host"), and what the command
/// takes on a named host instead.
pub(crate) fn synced_flag(cmd: &RepoCommand) -> Option<(&'static str, &'static str)> {
    let (branch, description, permission_mode, workflow, auto_merge, options, forge, takes) =
        match cmd {
            RepoCommand::Add {
                description,
                permission_mode,
                workflow,
                auto_merge,
                landing,
                specification,
                forge,
                ..
            } => (
                false,
                description,
                permission_mode,
                workflow,
                auto_merge,
                (landing, specification),
                forge,
                "PATH and --branch",
            ),
            RepoCommand::Update {
                branch,
                description,
                permission_mode,
                workflow,
                auto_merge,
                landing,
                specification,
                forge,
                ..
            } => (
                branch.is_some(),
                description,
                permission_mode,
                workflow,
                auto_merge,
                (landing, specification),
                forge,
                "ID and --path",
            ),
            RepoCommand::Ls | RepoCommand::Inspect { .. } | RepoCommand::Rm { .. } => return None,
        };
    [
        ("branch", branch),
        ("description", description.is_some()),
        ("permission-mode", permission_mode.is_some()),
        ("workflow", workflow.is_some()),
        ("auto-merge", auto_merge.is_some()),
        ("landing", options.0.is_some()),
        ("specification", options.1.is_some()),
        ("forge", forge.forge.is_some()),
    ]
    .into_iter()
    .find(|(_, set)| *set)
    .map(|(flag, _)| (flag, takes))
}

/// `repo ls`, as one host answers it.
pub(crate) async fn ls(client: &Client) -> Result<Listing> {
    let repos: Vec<RepositoryDto> = client.get_json("/v1/repositories").await?;
    let now = chrono::Utc::now();
    Listing::of(
        &repos,
        LS,
        |r| ls_row(r, now),
        empty_state("No repositories yet.", Some("ariadne repo add <path>")),
    )
}

pub(crate) async fn run(client: &Client, cmd: RepoCommand, format: Format) -> Result<()> {
    match cmd {
        RepoCommand::Add {
            path,
            auto_merge,
            branch,
            description,
            permission_mode,
            workflow,
            landing,
            specification,
            forge,
        } => {
            let repo: RepositoryDto = client
                .post_json(
                    "/v1/repositories",
                    &CreateRepositoryRequest {
                        auto_merge,
                        default_workflow: workflow,
                        path,
                        base_branch: branch,
                        description,
                        permission_mode,
                        landing: landing.map(|v| v.as_str().into()),
                        specification: specification.map(|v| v.as_str().into()),
                        forge: forge.update(),
                    },
                )
                .await?;
            print(format, &repo, || {
                outln!(
                    "{}",
                    ok_id_line(view().color, view().quiet, "created", &repo.id)
                )
            })?;
        }
        RepoCommand::Ls => ls(client).await?.print(format)?,
        RepoCommand::Inspect { id } => {
            let id = resolve::id(client, Kind::Repo, &id).await?;
            let r: RepositoryDto = client.get_json(&repo_path(&id)).await?;
            // An older daemon has no tunnel: the line then reads as a dash.
            let tunnel: Option<ForgeTunnelDto> = match r.forge {
                Some(_) => client.get_json("/v1/forge/tunnel").await.ok(),
                None => None,
            };
            print(format, &r, || print_kv(&inspect_rows(&r, tunnel.as_ref())))?;
        }
        RepoCommand::Update {
            id,
            path,
            auto_merge,
            branch,
            description,
            permission_mode,
            workflow,
            landing,
            specification,
            forge,
        } => {
            let id = resolve::id(client, Kind::Repo, &id).await?;
            let r: RepositoryDto = client
                .put_json(
                    &repo_path(&id),
                    &UpdateRepositoryRequest {
                        auto_merge,
                        default_workflow: workflow,
                        path,
                        base_branch: branch,
                        description,
                        permission_mode,
                        landing: landing.map(|v| v.as_str().into()),
                        specification: specification.map(|v| v.as_str().into()),
                        forge: forge.update(),
                    },
                )
                .await?;
            print(format, &r, || {
                outln!(
                    "{}",
                    ok_id_line(view().color, view().quiet, "updated", &r.id)
                )
            })?;
        }
        RepoCommand::Rm { id, yes } => {
            let id = resolve::id(client, Kind::Repo, &id).await?;
            let r: RepositoryDto = client.get_json(&repo_path(&id)).await?;
            let subject = Subject::new("repository", &r.path, &r.id);
            confirm("delete", &subject, &rm_question(&r, &subject), yes)?;
            client
                .send_no_content::<()>(http::Method::DELETE, &repo_path(&id), None)
                .await?;
            // The repository is gone, so there is no DTO left to print: what
            // the caller asked about, and that it happened.
            print(format, &json!({"repository": id, "deleted": true}), || {
                outln!("{}", ok_id_line(view().color, view().quiet, "deleted", &id))
            })?;
        }
    }
    Ok(())
}

/// One row of `repo ls`.
fn ls_row(r: &RepositoryDto, now: chrono::DateTime<chrono::Utc>) -> Vec<String> {
    vec![
        r.id.clone(),
        r.path.clone(),
        age(&r.created_at, now),
        r.base_branch.clone(),
        r.permission_mode.as_str().into(),
        r.default_workflow.clone(),
        r.landing.as_str().into(),
        r.specification.as_str().into(),
        r.forge.as_ref().map_or_else(|| "-".into(), forge_label),
        switch_label(r.auto_merge).into(),
        r.description.clone().unwrap_or_else(|| "-".into()),
    ]
}

/// The forge in a few words: `github acme/widgets on`.
fn forge_label(forge: &ForgeDto) -> String {
    format!(
        "{} {}/{} {}",
        forge.kind.as_str(),
        forge.owner,
        forge.name,
        switch_label(forge.enabled)
    )
}

/// A boolean switch, in the words a flag spells it: `on` or `off`.
fn switch_label(on: bool) -> &'static str {
    match on {
        true => "on",
        false => "off",
    }
}

/// What `repo inspect` prints, the forge block included.
fn inspect_rows(r: &RepositoryDto, tunnel: Option<&ForgeTunnelDto>) -> Vec<(&'static str, Kv)> {
    let mut rows = vec![
        ("id", Kv::id(r.id.clone())),
        ("path", r.path.clone().into()),
        ("branch", r.base_branch.clone().into()),
        ("permissions", r.permission_mode.as_str().into()),
        ("default workflow", r.default_workflow.clone().into()),
        ("landing", r.landing.as_str().into()),
        ("specification", r.specification.as_str().into()),
        ("auto merge", r.auto_merge.to_string().into()),
        (
            "description",
            r.description.clone().unwrap_or_else(|| "-".into()).into(),
        ),
    ];
    match &r.forge {
        None => rows.push(("forge", "-".into())),
        Some(forge) => {
            rows.push(("forge", forge_label(forge).into()));
            rows.extend([
                ("webhook", switch_label(forge.webhook_enabled).into()),
                (
                    "poll interval",
                    forge
                        .poll_interval_minutes
                        .map_or_else(|| "5 minutes (default)".into(), |m| format!("{m} minutes"))
                        .into(),
                ),
                ("webhook state", forge.webhook.state.clone().into()),
                (
                    "webhook URL",
                    forge
                        .webhook
                        .url
                        .clone()
                        .unwrap_or_else(|| "-".into())
                        .into(),
                ),
                (
                    "webhook error",
                    forge
                        .webhook
                        .error
                        .clone()
                        .unwrap_or_else(|| "-".into())
                        .into(),
                ),
                (
                    "webhook last delivery",
                    forge
                        .webhook
                        .last_delivery_at
                        .clone()
                        .unwrap_or_else(|| "-".into())
                        .into(),
                ),
                (
                    "fetch error",
                    forge
                        .webhook
                        .fetch_error
                        .clone()
                        .unwrap_or_else(|| "-".into())
                        .into(),
                ),
                (
                    "tunnel",
                    tunnel
                        .map_or_else(|| "-".into(), super::forge::label)
                        .into(),
                ),
                (
                    "forge remote",
                    format!("{} ({})", forge.remote, forge.host).into(),
                ),
                (
                    "forge login",
                    forge.login.clone().unwrap_or_else(|| "-".into()).into(),
                ),
            ]);
        }
    }
    rows.extend([
        ("created", Kv::meta(moment(&r.created_at))),
        ("updated", Kv::meta(moment(&r.updated_at))),
    ]);
    rows
}

fn repo_path(id: &str) -> String {
    format!("/v1/repositories/{id}")
}

/// What `repo rm` asks before it deletes: the checkout on disk is untouched,
/// so the question names the registration it is about to drop.
fn rm_question(r: &RepositoryDto, subject: &Subject) -> String {
    format!(
        "Delete the repository {} on {}?",
        subject.named(),
        r.base_branch
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::fixtures;

    #[test]
    fn the_repository_subject_column_is_title() {
        let table = crate::output::render_table(
            LS,
            &[vec![String::new(); LS.len()]],
            &crate::output::View::plain(),
        )
        .expect("table");
        let header = table.lines().next().expect("header");
        assert!(header.contains("TITLE"), "{table}");
        assert!(!header.contains("PATH"), "{table}");
    }

    fn forge(enabled: bool, login: Option<&str>) -> ForgeDto {
        ForgeDto {
            webhook: ariadne_api::repositories::WebhookDto {
                state: "live".into(),
                url: Some("https://hooks.example/webhooks/github/repo".into()),
                error: None,
                last_delivery_at: Some("2026-10-07T10:00:00Z".into()),
                fetch_error: Some("gh: HTTP 502".into()),
                rights_refused: false,
            },
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled,
            login: login.map(Into::into),
            webhook_enabled: true,
            poll_interval_minutes: None,
        }
    }

    /// `--webhook`, `--poll-interval` and `--reset-poll-interval` reach the
    /// request: the reset sends a null interval, and an interval outside 1 to
    /// 60 never leaves the command line (webhooks-and-tunnel).
    #[test]
    fn repo_update_sets_the_webhook_switch_and_the_poll_interval_or_resets_it() {
        #[derive(clap::Parser)]
        struct Repo {
            #[command(subcommand)]
            command: RepoCommand,
        }
        let parse = |argv: &[&str]| <Repo as clap::Parser>::try_parse_from(argv);
        let update = |argv: &[&str]| match parse(argv).expect("parses").command {
            RepoCommand::Update { forge, .. } => forge.update(),
            _ => unreachable!("update"),
        };
        let off = update(&["repo", "update", "01R", "--webhook", "off"]).expect("given");
        assert_eq!(off.webhook, Some(false));
        assert_eq!(off.enabled, None);
        assert_eq!(off.poll_interval_minutes, None);
        let set = update(&["repo", "update", "01R", "--poll-interval", "15"]).expect("given");
        assert_eq!(set.poll_interval_minutes, Some(Some(15)));
        let reset = update(&["repo", "update", "01R", "--reset-poll-interval"]).expect("given");
        assert_eq!(reset.poll_interval_minutes, Some(None));
        let body = serde_json::to_value(&reset).unwrap();
        assert!(body["poll_interval_minutes"].is_null(), "{body}");
        assert!(
            serde_json::to_value(&off)
                .unwrap()
                .get("poll_interval_minutes")
                .is_none(),
            "an untouched interval is absent, not null"
        );
        for argv in [
            ["repo", "update", "01R", "--poll-interval", "0"],
            ["repo", "update", "01R", "--poll-interval", "61"],
        ] {
            assert!(parse(&argv).is_err(), "{argv:?} is outside 1 to 60");
        }
        assert!(
            parse(&[
                "repo",
                "update",
                "01R",
                "--poll-interval",
                "5",
                "--reset-poll-interval"
            ])
            .is_err()
        );
    }

    /// `repo inspect` prints the switch and the interval.
    #[test]
    fn repo_inspect_prints_the_webhook_switch_and_the_poll_interval() {
        let mut f = forge(true, Some("octocat"));
        f.webhook_enabled = false;
        f.poll_interval_minutes = Some(15);
        let r = RepositoryDto {
            forge: Some(f),
            ..fixtures::repository("01A", "/repos/widgets", "main")
        };
        let block = crate::output::kv_block(&inspect_rows(&r, None), &crate::output::View::plain());
        assert!(
            block
                .lines()
                .any(|l| l.starts_with("webhook ") && l.trim_end().ends_with("off")),
            "{block}"
        );
        assert!(
            block
                .lines()
                .any(|l| l.starts_with("poll interval") && l.trim_end().ends_with("15 minutes")),
            "{block}"
        );
    }

    /// `--forge` reaches the request; `--review-model` and `--review-effort`
    /// are no flags of `add` or `update` any more, since every review now
    /// starts manually, through `PUT .../ariadne-review` (reviewing-a-request).
    #[test]
    fn repo_add_and_update_take_the_forge_flag_and_reject_the_review_pin_flags() {
        #[derive(clap::Parser)]
        struct Repo {
            #[command(subcommand)]
            command: RepoCommand,
        }
        let forge_of = |argv: &[&str]| {
            let parsed = <Repo as clap::Parser>::try_parse_from(argv).expect("parses");
            match parsed.command {
                RepoCommand::Add { forge, .. } | RepoCommand::Update { forge, .. } => {
                    forge.update()
                }
                _ => unreachable!("add or update"),
            }
        };
        let update = forge_of(&["repo", "update", "01R", "--forge", "on"])
            .expect("the forge flag was given");
        assert_eq!(update.enabled, Some(true));
        let off = forge_of(&["repo", "add", "/r", "--forge", "off"]).expect("given");
        assert_eq!(off.enabled, Some(false));
        assert!(forge_of(&["repo", "add", "/r"]).is_none());
        assert!(
            <Repo as clap::Parser>::try_parse_from([
                "repo",
                "update",
                "01R",
                "--babysit-model",
                "x"
            ])
            .is_err(),
            "a request of the user's own runs on its task's `pr` column, not on a pin"
        );

        for argv in [
            ["repo", "update", "01R", "--review-model", "stub:test-model"],
            ["repo", "update", "01R", "--review-effort", "high"],
            ["repo", "add", "/r", "--review-model", "stub:test-model"],
        ] {
            assert!(
                <Repo as clap::Parser>::try_parse_from(argv).is_err(),
                "{argv:?} should be an unknown flag"
            );
        }
    }

    #[test]
    fn repo_auto_merge_accepts_explicit_on_and_off() {
        #[derive(clap::Parser)]
        struct Repo {
            #[command(subcommand)]
            command: RepoCommand,
        }
        for (word, expected) in [("true", true), ("false", false)] {
            let parsed = <Repo as clap::Parser>::try_parse_from([
                "repo",
                "update",
                "01R",
                "--auto-merge",
                word,
            ])
            .unwrap();
            let RepoCommand::Update { auto_merge, .. } = parsed.command else {
                panic!("update")
            };
            assert_eq!(auto_merge, Some(expected));
        }
    }

    /// `--workflow` reaches `add` and `update` the way every other flag of
    /// theirs does, and every repository shows the one it hands new goals.
    #[test]
    fn repo_add_and_update_take_the_workflow_flag() {
        #[derive(clap::Parser)]
        struct Repo {
            #[command(subcommand)]
            command: RepoCommand,
        }
        let Repo {
            command: RepoCommand::Add { workflow, .. },
        } = <Repo as clap::Parser>::try_parse_from([
            "repo",
            "add",
            "/r",
            "--workflow",
            "develop-review-merge",
        ])
        .expect("parses")
        else {
            panic!("repo add")
        };
        assert_eq!(workflow.as_deref(), Some("develop-review-merge"));

        let Repo {
            command: RepoCommand::Update { workflow, .. },
        } = <Repo as clap::Parser>::try_parse_from([
            "repo",
            "update",
            "01R",
            "--workflow",
            "develop-review-pr",
        ])
        .expect("parses")
        else {
            panic!("repo update")
        };
        assert_eq!(workflow.as_deref(), Some("develop-review-pr"));
        assert!(
            <Repo as clap::Parser>::try_parse_from([
                "repo",
                "update",
                "01R",
                "--default-landing",
                "merge"
            ])
            .is_err(),
            "the flag of the landing is `--landing`"
        );

        assert_eq!(
            ls_row(
                &fixtures::repository("01A", "/r", "main"),
                chrono::Utc::now()
            )[LS.iter().position(|c| c.header == "workflow").unwrap()],
            fixtures::WORKFLOW
        );
        let with_workflow = RepositoryDto {
            auto_merge: false,
            landing: Default::default(),
            specification: Default::default(),
            default_workflow: "develop-review-pr".into(),
            ..fixtures::repository("01A", "/r", "main")
        };
        assert!(
            crate::output::kv_block(
                &inspect_rows(&with_workflow, None),
                &crate::output::View::plain()
            )
            .contains("develop-review-pr")
        );
    }

    #[test]
    fn a_repository_shows_its_landing_and_its_tool() {
        let r = RepositoryDto {
            landing: ariadne_core::Landing::Pr,
            ..fixtures::repository("01A", "/repos/widgets", "main")
        };
        let row = ls_row(&r, chrono::Utc::now());
        let cell = |header: &str| &row[LS.iter().position(|c| c.header == header).unwrap()];
        assert_eq!(cell("landing"), "pr");
        assert_eq!(cell("specification"), "openspec");

        let block = crate::output::kv_block(&inspect_rows(&r, None), &crate::output::View::plain());
        for (label, value) in [("landing", "pr"), ("specification", "openspec")] {
            assert!(
                block
                    .lines()
                    .any(|l| l.starts_with(label) && l.trim_end().ends_with(value)),
                "{block}"
            );
        }
    }

    /// The two options are synced settings, so a named host refuses them.
    #[test]
    fn the_two_options_are_refused_on_a_named_host() {
        #[derive(clap::Parser)]
        struct Repo {
            #[command(subcommand)]
            command: RepoCommand,
        }
        for (argv, flag) in [
            (["repo", "add", "/r", "--landing", "pr"], "landing"),
            (["repo", "update", "01R", "--landing", "pr"], "landing"),
            (
                ["repo", "update", "01R", "--specification", "openspec"],
                "specification",
            ),
        ] {
            let parsed = <Repo as clap::Parser>::try_parse_from(argv).expect("parses");
            assert_eq!(
                synced_flag(&parsed.command).map(|(flag, _)| flag),
                Some(flag),
                "{argv:?}"
            );
        }
    }

    #[test]
    fn repo_ls_shows_the_forge_column() {
        let now = chrono::Utc::now();
        let rows = [
            ls_row(
                &RepositoryDto {
                    forge: Some(forge(true, Some("octocat"))),
                    ..fixtures::repository("01A", "/repos/widgets", "main")
                },
                now,
            ),
            ls_row(&fixtures::repository("01B", "/repos/local", "main"), now),
        ];
        let table =
            crate::output::render_table(LS, &rows, &crate::output::View::plain()).expect("table");
        let mut lines = table.lines();
        assert!(lines.next().unwrap().contains("FORGE"), "{table}");
        assert!(
            lines.next().unwrap().contains("github acme/widgets on"),
            "{table}"
        );
        assert!(!table.contains("github acme/widgets off"), "{table}");
    }

    #[test]
    fn repo_inspect_prints_the_forge_block_with_the_login() {
        let r = RepositoryDto {
            forge: Some(forge(true, Some("octocat"))),
            ..fixtures::repository("01A", "/repos/widgets", "main")
        };
        let tunnel = ForgeTunnelDto {
            enabled: true,
            state: ariadne_api::repositories::TunnelState::Down,
            url: None,
            listen: Some("127.0.0.1:49152".into()),
            since: "2026-10-08T10:00:00.000Z".into(),
            error: Some("connection refused".into()),
        };
        let block = crate::output::kv_block(
            &inspect_rows(&r, Some(&tunnel)),
            &crate::output::View::plain(),
        );
        assert!(
            block
                .lines()
                .any(|l| l.starts_with("tunnel") && l.trim_end().ends_with("down")),
            "the tunnel line follows the webhook block: {block}"
        );
        assert!(block.contains("github acme/widgets on"), "{block}");
        assert!(block.contains("origin (github.com)"), "{block}");
        assert!(block.contains("octocat"), "{block}");
        assert!(
            block.contains("webhook state") && block.contains("live"),
            "{block}"
        );
        assert!(
            block.contains("https://hooks.example/webhooks/github/repo"),
            "{block}"
        );
        assert!(block.contains("webhook error"), "{block}");
        assert!(
            block
                .lines()
                .any(|l| l.starts_with("fetch error") && l.contains("gh: HTTP 502")),
            "{block}"
        );
        assert!(block.contains("2026-10-07T10:00:00Z"), "{block}");
        assert!(!block.contains("babysit"), "{block}");

        let none = fixtures::repository("01B", "/repos/local", "main");
        let block =
            crate::output::kv_block(&inspect_rows(&none, None), &crate::output::View::plain());
        assert!(
            block
                .lines()
                .any(|l| l.starts_with("forge") && l.trim_end().ends_with('-'))
        );
    }
}
