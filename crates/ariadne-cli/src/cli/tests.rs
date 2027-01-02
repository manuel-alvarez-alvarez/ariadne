//! The command tree as a conformance table: every leaf classified, and the
//! spellings scripts depend on pinned to the field they land in.

use super::*;

use clap::FromArgMatches;

use ariadne_core::{GoalStatus, PermissionMode, Seat, SessionStatus, TaskStatus};

use crate::commands::dashboard::DashboardCommand;
use crate::commands::models::ModelsCommand;
use crate::commands::permissions::{
    AiPermissionsCommand, LearnedPermissionsCommand, PermissionsCommand,
};
use crate::commands::skill::SkillCommand;
use crate::commands::workflow::WorkflowCommand;
use crate::output::ColorChoice;

/// clap's own consistency check over the whole tree, shadowed `--format`
/// arguments included.
#[test]
fn the_command_tree_is_well_formed() {
    command().debug_assert();
}

/// The command groups: every one of them is a screen someone lands on from
/// `ariadne --help`, so every one of them has to read the same way.
const GROUPS: &[&str] = &[
    "agent",
    "ai-gateway",
    "dashboard",
    "daemon",
    "goal",
    "permissions",
    "pr",
    "repo",
    "session",
    "skill",
    "task",
    "workflow",
];

/// The root and every group say what they are for, list the two global flags
/// under a heading of their own, and end in examples. A screen missing one of
/// those is a screen someone has to guess the rest of.
#[test]
fn the_root_and_every_group_are_one_help_screen_shape() {
    let mut screens = vec![vec![]];
    screens.extend(GROUPS.iter().map(|group| vec![*group]));
    for path in screens {
        let name = path.join(" ");
        let help = long_help(&path);
        assert!(help.contains("Global options:"), "{name}: {help}");
        assert!(help.contains("\nExamples:\n"), "{name}: no examples");
        assert!(
            help.contains("--endpoint <ENDPOINT>") && help.contains("--format <FORMAT>"),
            "{name}: {help}"
        );
        assert!(
            subcommand(&path).get_long_about().is_some(),
            "{name}: nothing says what it is for"
        );
    }
}

/// `--endpoint` reads the environment where the endpoint is resolved rather
/// than through clap, so no help screen carries the value this shell happens
/// to have and no usage line reads as though the flag were required — which
/// is exactly what an `env =` on it used to do wherever `ARIADNE_SOCKET` was
/// set.
#[test]
fn no_help_screen_leaks_the_endpoint_of_the_shell_it_runs_in() {
    for path in [vec![], vec!["goal"], vec!["repo"], vec!["task", "create"]] {
        let name = path.join(" ");
        let help = long_help(&path);
        assert!(!help.contains("[env:"), "{name}: {help}");
        let usage = help
            .lines()
            .find(|line| line.starts_with("Usage:"))
            .unwrap_or_else(|| panic!("{name}: no usage line"));
        assert!(!usage.contains("--endpoint"), "{name}: {usage}");
    }
}

/// The old pipeline's words are gone from every help screen: a task is
/// staffed one agent per workflow column, so no screen offers an author or a
/// reviewer. Only the repository commands name a landing, which is an option of
/// a repository. The `reviewer` seat is the pull request review session's and
/// stays where a seat is named.
#[test]
fn no_help_screen_names_an_author_or_a_reviewer() {
    fn screens(cmd: &clap::Command, path: &mut Vec<String>, out: &mut Vec<(String, String)>) {
        out.push((path.join(" "), cmd.clone().render_long_help().to_string()));
        for sub in cmd.get_subcommands() {
            path.push(sub.get_name().to_string());
            screens(sub, path, out);
            path.pop();
        }
    }
    let mut out = Vec::new();
    screens(&built(), &mut Vec::new(), &mut out);
    assert!(out.len() > 50, "the walk reached {} screens", out.len());
    for (name, help) in out {
        let lower = help.to_lowercase();
        for gone in ["author", "--reviewer", "no-reviewer"] {
            assert!(!lower.contains(gone), "{name} names {gone}: {help}");
        }
        if !name.starts_with("repo") {
            assert!(!lower.contains("landing"), "{name} names a landing: {help}");
        }
    }
}

/// A description nobody gave is empty, which is what the daemon is sent; the
/// help has no business printing `[default: ""]` at a reader.
#[test]
fn an_empty_description_is_not_advertised_as_a_default() {
    for path in [["goal", "create"], ["task", "create"]] {
        let help = long_help(&path);
        assert!(help.contains("-d, --description"), "{help}");
        assert!(!help.contains("[default: \"\"]"), "{help}");
    }
}

#[test]
fn a_goal_takes_one_repository_flag() {
    let args = [
        "ariadne",
        "goal",
        "create",
        "--model",
        "stub:test-model",
        "--repo",
        "/work/one",
    ];
    assert!(Cli::try_parse_from(args).is_ok());
    let repeated = args.into_iter().chain(["--repo", "/work/two"]);
    let error = Cli::try_parse_from(repeated)
        .err()
        .expect("a second --repo must fail");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn an_issue_can_supply_the_goal_title_and_repository() {
    let Command::Goal {
        command:
            GoalCommand::Create {
                title,
                description,
                from_issue,
                repo,
                ..
            },
    } = parse(&[
        "ariadne",
        "goal",
        "create",
        "--from-issue",
        "https://github.com/acme/widgets/issues/12",
        "--model",
        "stub:test-model",
    ])
    .command
    else {
        panic!("goal create")
    };
    assert_eq!(title, None);
    assert_eq!(description, None);
    assert!(repo.is_none());
    assert_eq!(
        from_issue.as_deref(),
        Some("https://github.com/acme/widgets/issues/12")
    );

    let Command::Issue {
        command: IssueCommand::Ls { repo, all },
    } = parse(&["ariadne", "issue", "ls", "--repo", "/work/widgets", "--all"]).command
    else {
        panic!("issue ls")
    };
    assert_eq!(repo, "/work/widgets");
    assert!(all);
}

/// Every command a user can actually run, and whether `--format` shapes
/// what it prints. Hidden internal commands are in here too: `--format`
/// is global, so it reaches them whether or not anyone meant it to.
const LEAVES: &[(&str, bool)] = &[
    ("host add", true),
    ("host edit", true),
    ("host ls", true),
    ("host reconnect", true),
    ("host rm", true),
    ("host resume", true),
    ("host inspect", true),
    ("host review", true),
    ("host setup", true),
    ("host setup-status", true),
    ("host setups", true),
    ("host discard", true),
    ("host update", true),
    ("host update-status", true),
    ("agent install", true),
    ("agent ls", true),
    ("agent refresh", true),
    ("agent uninstall", true),
    ("agent update", true),
    ("agent upgrade", true),
    ("ai-gateway add", true),
    ("ai-gateway coding add", true),
    ("ai-gateway coding ls", true),
    ("ai-gateway coding rm", true),
    ("ai-gateway default", true),
    ("ai-gateway edit", true),
    ("ai-gateway ls", true),
    ("ai-gateway models", true),
    ("ai-gateway rm", true),
    ("attach", false),
    ("attention", true),
    ("attention dismiss", false),
    ("completions", false),
    ("completions install", false),
    ("daemon logs", false),
    ("daemon maintenance", true),
    ("daemon restart", true),
    ("daemon start", true),
    ("daemon status", true),
    ("daemon stop", true),
    ("dashboard get", true),
    ("dashboard ls", true),
    ("dashboard reset", true),
    ("dashboard rm", true),
    ("dashboard set", true),
    ("doctor", true),
    ("events", true),
    ("goal attach", false),
    ("goal cancel", true),
    ("goal complete", true),
    ("goal create", true),
    ("goal inspect", true),
    ("goal ls", true),
    ("goal rm", true),
    ("forge tunnel", true),
    ("issue ls", true),
    ("mcp serve", false),
    ("models disable", true),
    ("models enable", true),
    ("models ls", true),
    ("models rank", true),
    ("models show", true),
    ("permissions ai disable", true),
    ("permissions ai enable", true),
    ("permissions ai set", true),
    ("permissions ai show", true),
    ("permissions learned list", true),
    ("permissions learned rm", true),
    ("permissions learned scope", true),
    ("permissions learned show", true),
    ("permissions ai test", true),
    ("pr ls", true),
    ("pr inspect", true),
    ("pr search", true),
    ("pr refresh", true),
    ("pr review", true),
    ("pr babysit", true),
    ("repo add", true),
    ("repo inspect", true),
    ("repo ls", true),
    ("repo rm", true),
    ("repo update", true),
    ("session inspect", true),
    ("session kill", true),
    ("session logs", true),
    ("session ls", true),
    ("session resume", true),
    ("session send", true),
    ("session switch", true),
    ("skill create", true),
    ("skill get", true),
    ("skill inspect", true),
    ("skill ls", true),
    ("skill reset", true),
    ("skill rm", true),
    ("skill set", true),
    ("query", true),
    ("task approve", true),
    ("task attach", false),
    ("task cancel", true),
    ("task create", true),
    ("task diff", true),
    ("task history", true),
    ("task inspect", true),
    ("task logs", true),
    ("task ls", true),
    ("task move", true),
    ("task retry", true),
    ("task rm", true),
    ("task send-back", true),
    ("task update", true),
    ("update check", true),
    ("update install", true),
    ("version", true),
    ("workflow check", true),
    ("workflow create", true),
    ("workflow ls", true),
    ("workflow reset", true),
    ("workflow rm", true),
    ("workflow show", true),
    ("workflow update", true),
];

/// The list above is the whole tree, so a command added later is not
/// classified by accident: it fails here until someone says whether
/// `--format` means anything to it.
#[test]
fn every_command_in_the_tree_is_classified() {
    let mut expected: Vec<&str> = LEAVES.iter().map(|(path, _)| *path).collect();
    expected.sort_unstable();
    assert_eq!(leaf_paths(), expected);
}

#[test]
fn format_is_advertised_exactly_where_it_is_honored() {
    let cmd = built();
    for (path, honored) in LEAVES {
        let path: Vec<&str> = path.split(' ').collect();
        assert_eq!(
            advertises(&cmd, &path, "format"),
            *honored,
            "--format is {} on {path:?}",
            if *honored { "missing" } else { "advertised" }
        );
    }
}

/// Transcript filters belong to both ways of naming a session transcript.
#[test]
fn transcript_filters_are_pinned_on_both_log_commands() {
    let cmd = built();
    for leaf in ["session logs", "task logs"] {
        let path: Vec<&str> = leaf.split(' ').collect();
        for flag in ["tail", "since", "kind"] {
            assert!(advertises(&cmd, &path, flag), "--{flag} on {leaf:?}");
        }
    }

    let Command::Session {
        command: SessionCommand::Logs {
            tail, since, kinds, ..
        },
    } = parse(&[
        "ariadne",
        "session",
        "logs",
        "01SESSION",
        "--tail",
        "2",
        "--since",
        "10m",
        "--kind",
        "agent_message",
        "--kind",
        "plan",
    ])
    .command
    else {
        panic!("session logs");
    };
    assert_eq!(tail, Some(2));
    assert!(since.is_some());
    assert_eq!(kinds, ["agent_message", "plan"]);

    let Command::Task {
        command: TaskCommand::Logs {
            tail, since, kinds, ..
        },
    } = parse(&[
        "ariadne",
        "task",
        "logs",
        "01TASK",
        "--tail",
        "3",
        "--since",
        "2026-09-11T10:00:00Z",
        "--kind",
        "agent_thought",
    ])
    .command
    else {
        panic!("task logs");
    };
    assert_eq!(tail, Some(3));
    assert!(since.is_some());
    assert_eq!(kinds, ["agent_thought"]);
}

/// Table flags belong to listings, quiet belongs to listings and mutations,
/// and the pager flag belongs to long output.
///
/// Every path they name is checked against the real tree at the same time: a
/// renamed subcommand would otherwise quietly stop advertising its own flags.
#[test]
fn the_listing_flags_are_advertised_exactly_where_they_are_honored() {
    let cmd = built();
    let leaves = leaf_paths();
    for named in LISTINGS.iter().chain(PAGED) {
        assert!(
            leaves.iter().any(|leaf| leaf == named),
            "no such command: {named}"
        );
    }
    for leaf in &leaves {
        let path: Vec<&str> = leaf.split(' ').collect();
        let listing = LISTINGS.contains(&leaf.as_str());
        for id in ["no_trunc", "layout", "columns"] {
            assert_eq!(advertises(&cmd, &path, id), listing, "{id} on {leaf:?}");
        }
        assert_eq!(
            advertises(&cmd, &path, "quiet"),
            QUIET_OUTPUT.contains(&leaf.as_str()),
            "quiet on {leaf:?}"
        );
        assert_eq!(
            advertises(&cmd, &path, "no_pager"),
            PAGED.contains(&leaf.as_str()),
            "--no-pager on {leaf:?}"
        );
        // Colour goes wherever output does, which is wherever `--format`
        // does: the two answer the same question about the same commands.
        // `host add` and `host edit` take `--color` for the host itself.
        if !matches!(leaf.as_str(), "host add" | "host edit") {
            assert_eq!(
                advertises(&cmd, &path, "color"),
                advertises(&cmd, &path, "format"),
                "--color on {leaf:?}"
            );
        }
    }
}

/// `--watch` belongs to the commands whose table is a live picture of state —
/// redrawn on every event through `follow::watch` — and nowhere else, so
/// `ariadne task cancel --help` never advertises a flag it ignores.
///
/// Every path [`WATCHED`] names is checked against the real tree too: a
/// renamed subcommand would otherwise quietly stop advertising its own flag.
#[test]
fn the_watch_flag_is_advertised_exactly_where_it_is_honored() {
    let cmd = built();
    let leaves = leaf_paths();
    for named in WATCHED {
        assert!(
            leaves.iter().any(|leaf| leaf == named),
            "no such command: {named}"
        );
    }
    for leaf in &leaves {
        let path: Vec<&str> = leaf.split(' ').collect();
        assert_eq!(
            advertises(&cmd, &path, "watch"),
            WATCHED.contains(&leaf.as_str()),
            "--watch on {leaf:?}"
        );
    }
}

/// The display flags are global, so they may be typed before the subcommand
/// or after it, and every one of them lands in the field the renderer reads.
#[test]
fn the_display_flags_parse_on_either_side_of_the_subcommand() {
    let before = parse(&[
        "ariadne",
        "--color",
        "never",
        "--no-trunc",
        "-q",
        "-o",
        "wide",
        "--columns",
        "id,title",
        "task",
        "ls",
    ]);
    let after = parse(&[
        "ariadne",
        "task",
        "ls",
        "--color",
        "never",
        "--no-trunc",
        "-q",
        "-o",
        "wide",
        "--columns",
        "id,title",
    ]);
    for cli in [before, after] {
        assert_eq!(cli.color, ColorChoice::Never);
        assert!(cli.no_trunc);
        assert!(cli.quiet);
        assert_eq!(cli.layout, Layout::Wide);
        assert_eq!(cli.columns, ["id", "title"]);
    }

    let plain = parse(&["ariadne", "task", "ls"]);
    assert_eq!(plain.color, ColorChoice::Auto);
    assert_eq!(plain.layout, Layout::Normal);
    assert!(!plain.quiet && !plain.no_trunc && !plain.no_pager);
    assert!(plain.columns.is_empty());
    assert!(
        try_parse(&["ariadne", "task", "ls", "--color", "purple"]).is_err(),
        "a colour choice is one of three words"
    );
}

#[test]
fn quiet_parses_after_a_mutation() {
    assert!(
        parse(&[
            "ariadne",
            "goal",
            "create",
            "-q",
            "--title",
            "x",
            "--repo",
            "r",
            "--model",
            "codex-acp:m",
        ])
        .quiet
    );
    assert!(parse(&["ariadne", "session", "send", "01SESSION", "yes", "-q"]).quiet);
}

#[test]
fn session_ls_takes_filters_pages_and_all() {
    let Command::Session {
        command:
            SessionCommand::Ls {
                agent,
                dir,
                since,
                until,
                search,
                limit,
                cursor,
                all,
                ..
            },
    } = parse(&[
        "ariadne",
        "session",
        "ls",
        "--agent",
        "codex-acp",
        "--dir",
        "/work/api",
        "--since",
        "2026-09-01",
        "--until",
        "2026-09-12T12:30:00+02:00",
        "--search",
        "rate limit",
        "--limit",
        "25",
        "--all",
    ])
    .command
    else {
        panic!("session ls");
    };

    assert_eq!(agent.as_deref(), Some("codex-acp"));
    assert_eq!(dir.as_deref(), Some("/work/api"));
    assert_eq!(since.as_deref(), Some("2026-09-01T00:00:00Z"));
    assert_eq!(until.as_deref(), Some("2026-09-12T12:30:00+02:00"));
    assert_eq!(search.as_deref(), Some("rate limit"));
    assert_eq!(limit, Some(25));
    assert_eq!(cursor, None);
    assert!(all);
}

#[test]
fn session_ls_all_and_cursor_are_exclusive() {
    assert!(try_parse(&["ariadne", "session", "ls", "--all", "--cursor", "next-page",]).is_err());
}

/// Every `ls` that hides finished work behind `--all` takes the same short
/// flag for it.
#[test]
fn a_listing_hides_what_is_finished_behind_the_same_flag() {
    let all = |argv: &[&str]| match parse(argv).command {
        Command::Goal {
            command: GoalCommand::Ls { all, .. },
        } => all,
        Command::Task {
            command: TaskCommand::Ls { all, .. },
        } => all,
        Command::Session {
            command: SessionCommand::Ls { all, .. },
        } => all,
        _ => panic!("ls"),
    };
    for argv in [
        vec!["ariadne", "goal", "ls"],
        vec!["ariadne", "task", "ls"],
        vec!["ariadne", "session", "ls"],
    ] {
        assert!(!all(&argv), "{argv:?} lists what is going on");
        let mut with = argv.clone();
        with.push("-a");
        assert!(all(&with), "{with:?} lists everything");
    }
}

/// A path in [`NO_FORMAT`] that names no command hides nothing —
/// `mut_subcommand` shrugs at a name it does not know.
#[test]
fn every_no_format_path_names_a_real_command() {
    let mut cmd = command();
    cmd.build();
    for path in NO_FORMAT {
        let mut sub = &cmd;
        for name in *path {
            sub = sub
                .find_subcommand(name)
                .unwrap_or_else(|| panic!("NO_FORMAT names no command: {path:?}"));
        }
    }
}

/// Every filter takes the daemon's own spelling and nothing else, so a value
/// that is not one is clap's refusal here rather than a request the daemon has
/// to turn down — and `goal ls --status` takes as many as the caller likes.
#[test]
fn a_filter_takes_only_the_values_the_daemon_knows() {
    let statuses = |args: &[&str]| {
        let mut argv = vec!["ariadne", "goal", "ls"];
        argv.extend_from_slice(args);
        let Command::Goal {
            command: GoalCommand::Ls { statuses, .. },
        } = parse(&argv).command
        else {
            panic!("goal ls");
        };
        statuses
    };
    assert_eq!(statuses(&[]), []);
    assert_eq!(
        statuses(&["--status", "active", "--status", "completed"]),
        [GoalStatus::Active, GoalStatus::Completed]
    );
    assert_eq!(
        statuses(&["--status", "planning"]),
        [GoalStatus::Planning],
        "a status is spelled on the command line the way the daemon spells it"
    );
    let Err(err) = try_parse(&["ariadne", "goal", "ls", "--status", "done"]) else {
        panic!("\"done\" is not a goal status");
    };
    let msg = err.to_string();
    assert!(msg.contains("invalid value 'done'"), "{msg}");
    assert!(msg.contains("completed"), "the refusal lists the real ones");

    // The seats: the orchestrator, the agent of a task's column, the reviewer
    // and the keeper of a pull request, and the explainer of a change.
    for (word, seat) in [
        ("orchestrator", Seat::Orchestrator),
        ("agent", Seat::Agent),
        ("reviewer", Seat::Reviewer),
        ("keeper", Seat::Keeper),
        ("explainer", Seat::Explainer),
    ] {
        let Command::Session {
            command: SessionCommand::Ls { seat: parsed, .. },
        } = parse(&["ariadne", "session", "ls", "--seat", word]).command
        else {
            panic!("session ls");
        };
        assert_eq!(parsed, Some(seat), "{word}");
    }
    for gone in ["critic", "author"] {
        assert!(
            try_parse(&["ariadne", "session", "ls", "--seat", gone]).is_err(),
            "{gone} is no seat, so it is a usage error"
        );
    }

    let Command::Task {
        command: TaskCommand::Ls { statuses, .. },
    } = parse(&["ariadne", "task", "ls", "--status", "finished"]).command
    else {
        panic!("task ls");
    };
    assert_eq!(statuses, [TaskStatus::Finished]);
    for gone in [
        "integrating",
        "under-review",
        "changes-requested",
        "approved",
    ] {
        assert!(
            try_parse(&["ariadne", "task", "ls", "--status", gone]).is_err(),
            "{gone}: a task is in one of six statuses, and the review ones are gone"
        );
    }
}

/// A status is typed either way round: the kebab-case spelling the help
/// prints and the completions offer, and the snake_case one the daemon, the
/// API and `--format json` answer with — so a status read off a listing is a
/// status that can be typed straight back in.
#[test]
fn a_status_is_spelled_in_kebab_or_in_snake() {
    assert_eq!(task_statuses(&["in-progress"]), [TaskStatus::InProgress]);
    assert_eq!(task_statuses(&["in_progress"]), [TaskStatus::InProgress]);
    // And so is every other enum a flag takes.
    let Command::Repo {
        command: RepoCommand::Add {
            permission_mode, ..
        },
    } = parse(&["ariadne", "repo", "add", "/r", "--permission-mode", "learn"]).command
    else {
        panic!("repo add");
    };
    assert_eq!(permission_mode, Some(PermissionMode::Learn));
    // A permission mode is the repository's alone: no task takes one.
    assert!(
        try_parse(&[
            "ariadne",
            "task",
            "create",
            "01GOAL",
            "--title",
            "t",
            "--agent",
            "develop=claude-agent-acp:claude-sonnet-5",
            "--permission-mode",
            "learn",
        ])
        .is_err()
    );
}

/// Several statuses ride on one `ls`, comma-separated or on a flag each, and
/// every `ls` takes them the same way.
#[test]
fn several_statuses_ride_on_one_flag() {
    let both = [TaskStatus::InProgress, TaskStatus::Finished];
    assert_eq!(task_statuses(&["in_progress,finished"]), both);
    assert_eq!(task_statuses(&["in-progress", "finished"]), both);

    let Command::Session {
        command: SessionCommand::Ls { statuses, .. },
    } = parse(&["ariadne", "session", "ls", "--status", "idle,exited"]).command
    else {
        panic!("session ls");
    };
    assert_eq!(statuses, [SessionStatus::Idle, SessionStatus::Exited]);
}

/// A value that is neither spelling is refused where it was typed, quoted as
/// it was typed, with the spellings the help prints listed back.
#[test]
fn a_status_that_is_no_spelling_of_one_lists_the_real_ones() {
    let err = try_parse(&["ariadne", "task", "ls", "--status", "in progress"])
        .map(|_| ())
        .expect_err("no such status")
        .to_string();
    assert!(err.contains("invalid value 'in progress'"), "{err}");
    assert!(err.contains("in-progress"), "{err}");
}

/// The statuses one `task ls` line asked for.
fn task_statuses(values: &[&str]) -> Vec<TaskStatus> {
    let mut argv = vec!["ariadne", "task", "ls"];
    for value in values {
        argv.extend_from_slice(&["--status", value]);
    }
    let Command::Task {
        command: TaskCommand::Ls { statuses, .. },
    } = parse(&argv).command
    else {
        panic!("task ls");
    };
    statuses
}

/// What each agent runs on is chosen on the way in, as one string: `--model`
/// for the orchestrator, `--agent STEP[:SKILLS]=MODEL` per workflow column,
/// and every spelling lands in the field the request is built from. A model
/// is required, so every spelling carries one.
#[test]
fn a_model_can_be_chosen_for_every_agent_on_the_line() {
    let orchestrator = |args: &[&str]| {
        let mut argv = vec![
            "ariadne", "goal", "create", "--title", "Ship it", "--repo", "01REPO",
        ];
        argv.extend_from_slice(args);
        let Command::Goal {
            command: GoalCommand::Create { model, .. },
        } = parse(&argv).command
        else {
            panic!("goal create")
        };
        model
    };
    assert_eq!(
        orchestrator(&["--model", "codex-acp:gpt-5.3-codex"]),
        "codex-acp:gpt-5.3-codex",
        "a model travels as it was typed"
    );

    let Command::Task {
        command: TaskCommand::Create { agents, .. },
    } = parse(&[
        "ariadne",
        "task",
        "create",
        "01GOAL",
        "--title",
        "Do it",
        "--agent",
        "develop:coding,documentation=claude-agent-acp:claude-opus-5",
        "--agent",
        "review:code-review=codex-acp:o3",
        "--agent",
        "merge=opencode-acp:ollama/llama3:8b",
    ])
    .command
    else {
        panic!("task create")
    };
    assert_eq!(
        agents
            .iter()
            .map(|a| (
                a.step.as_deref().unwrap(),
                a.skills.join(","),
                a.model.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                "develop",
                "coding,documentation".to_string(),
                "claude-agent-acp:claude-opus-5"
            ),
            ("review", "code-review".to_string(), "codex-acp:o3"),
            ("merge", String::new(), "opencode-acp:ollama/llama3:8b"),
        ],
        "one agent per column, in the order they were typed"
    );

    let edited = |args: &[&str]| {
        let mut argv = vec!["ariadne", "task", "update", "01TASK"];
        argv.extend_from_slice(args);
        let Command::Task {
            command: TaskCommand::Update { agents, .. },
        } = parse(&argv).command
        else {
            panic!("task update")
        };
        agents
    };
    assert_eq!(
        edited(&["--agent", "develop=codex-acp:gpt-5.3-codex"])
            .iter()
            .map(|a| a.model.as_str())
            .collect::<Vec<_>>(),
        ["codex-acp:gpt-5.3-codex"]
    );
    assert!(edited(&["--title", "Do it better"]).is_empty());
}

/// A model is required wherever an agent is chosen: `goal create` refuses a
/// line with no `--model`, `task create` a line with no `--agent`, and an
/// agent slot the `=MODEL` half — there is no agent default to hand a pin
/// back to, so `default` names no agent either.
#[test]
fn a_line_with_no_model_is_a_usage_error() {
    assert!(
        try_parse(&[
            "ariadne", "goal", "create", "--title", "Ship it", "--repo", "01REPO",
        ])
        .is_err(),
        "goal create parses with no --model"
    );

    assert!(
        try_parse(&["ariadne", "task", "create", "01GOAL", "--title", "Do it"]).is_err(),
        "task create parses with no --agent"
    );

    let err = try_parse(&[
        "ariadne",
        "task",
        "create",
        "01GOAL",
        "--title",
        "Do it",
        "--agent",
        "develop:coding,testing",
    ])
    .map(|_| ())
    .expect_err("an agent with no model")
    .to_string();
    assert!(err.contains("a model is required"), "{err}");
    assert!(err.contains("STEP=MODEL"), "{err}");

    // A bare agent parses nowhere: it names no model.
    let err = try_parse(&[
        "ariadne",
        "task",
        "update",
        "01TASK",
        "--agent",
        "develop=codex-acp",
    ])
    .map(|_| ())
    .expect_err("a bare agent")
    .to_string();
    assert!(err.contains("`codex-acp` names no agent"), "{err}");
    assert!(err.contains("a model is required"), "{err}");

    let err = try_parse(&[
        "ariadne",
        "task",
        "update",
        "01TASK",
        "--agent",
        "develop=default",
    ])
    .map(|_| ())
    .expect_err("default is no model")
    .to_string();
    assert!(err.contains("names no agent"), "{err}");

    // Whitespace after the colon is an empty model too: it would create a
    // pin and launch a model no agent has.
    let err = try_parse(&[
        "ariadne",
        "task",
        "update",
        "01TASK",
        "--agent",
        "develop=codex-acp: ",
    ])
    .map(|_| ())
    .expect_err("whitespace is no model")
    .to_string();
    assert!(err.contains("no model after the `:`"), "{err}");
    assert!(err.contains("a model is required"), "{err}");
}

/// `--agent STEP[:SKILLS]=MODEL[@EFFORT]` staffs one workflow column at a
/// time, and is the one way a task is staffed: every half parses, a missing
/// model is refused where it was typed, and the pin flags of the old
/// one-agent task — `--model`, `--effort` — are gone rather than ignored.
#[test]
fn an_agent_slot_names_its_column_skills_model_and_effort() {
    let Command::Task {
        command: TaskCommand::Create { agents, .. },
    } = parse(&[
        "ariadne",
        "task",
        "create",
        "01GOAL",
        "--title",
        "Do it",
        "--agent",
        "develop:coding=codex-acp:gpt-5.6-sol@xhigh",
        "--agent",
        "review=claude-agent-acp:claude-opus-5",
    ])
    .command
    else {
        panic!("task create")
    };
    assert_eq!(agents.len(), 2);
    assert_eq!(agents[0].step.as_deref(), Some("develop"));
    assert_eq!(agents[0].skills, ["coding"]);
    assert_eq!(agents[0].model, "codex-acp:gpt-5.6-sol");
    assert_eq!(agents[0].effort.as_deref(), Some("xhigh"));
    assert_eq!(agents[1].step.as_deref(), Some("review"));
    assert!(agents[1].skills.is_empty(), "empty means the column's own");

    let err = try_parse(&[
        "ariadne", "task", "create", "01GOAL", "--title", "Do it", "--agent", "develop",
    ])
    .map(|_| ())
    .expect_err("an agent slot with no model")
    .to_string();
    assert!(err.contains("a model is required"), "{err}");
    assert!(err.contains("STEP=MODEL"), "{err}");

    // `task create` with no `--agent` staffs nobody, which is a usage error.
    assert!(try_parse(&["ariadne", "task", "create", "01GOAL", "--title", "Do it"]).is_err());

    let Command::Task {
        command: TaskCommand::Update { agents, .. },
    } = parse(&[
        "ariadne",
        "task",
        "update",
        "01TASK",
        "--agent",
        "develop=codex-acp:gpt-5.6-sol",
    ])
    .command
    else {
        panic!("task update")
    };
    assert_eq!(agents.len(), 1);

    // The staffing flags of the old pipeline are gone, not ignored: a line
    // that still carries one is refused.
    for gone in [
        &["--model", "codex-acp:o3"][..],
        &["--effort", "high"][..],
        &["--reviewer", "code-review=codex-acp:o3"][..],
        &["--no-reviewer"][..],
    ] {
        let mut argv = vec!["ariadne", "task", "update", "01TASK"];
        argv.extend_from_slice(gone);
        assert!(try_parse(&argv).is_err(), "{gone:?} still parses");
    }
    for gone in [
        &["--author", "coding=codex-acp:o3"][..],
        &["--reviewer", "code-review=codex-acp:o3"][..],
        &["--no-reviewer"][..],
    ] {
        let mut argv = vec![
            "ariadne",
            "task",
            "create",
            "01GOAL",
            "--title",
            "Do it",
            "--agent",
            "develop=codex-acp:o3",
        ];
        argv.extend_from_slice(gone);
        assert!(try_parse(&argv).is_err(), "{gone:?} still parses");
    }
}

/// `goal create --workflow` names the workflow every task of the goal runs
/// on, and the `--landing` of the old pipeline is gone — a workflow's own
/// gates say how every task of the goal ends.
#[test]
fn goal_create_workflow_sends_the_name_and_landing_is_gone() {
    let Command::Goal {
        command: GoalCommand::Create { workflow, .. },
    } = parse(&[
        "ariadne",
        "goal",
        "create",
        "--title",
        "Ship it",
        "--repo",
        "01REPO",
        "--model",
        "codex-acp:gpt-5.3-codex",
        "--workflow",
        "develop-review-land",
    ])
    .command
    else {
        panic!("goal create")
    };
    assert_eq!(workflow.as_deref(), Some("develop-review-land"));

    assert!(
        try_parse(&[
            "ariadne",
            "goal",
            "create",
            "--title",
            "Ship it",
            "--repo",
            "01REPO",
            "--model",
            "codex-acp:gpt-5.3-codex",
            "--landing",
            "merge",
        ])
        .is_err(),
        "a workflow's own gates say how a task ends, so --landing is gone"
    );
}

#[test]
fn session_switch_requires_a_model_and_accepts_effort_default() {
    let err = try_parse(&[
        "ariadne",
        "session",
        "switch",
        "01SESSION",
        "--model",
        "default",
    ])
    .err()
    .expect("default is no model")
    .to_string();
    assert!(err.contains("a model is required"), "{err}");
    try_parse(&[
        "ariadne",
        "session",
        "switch",
        "01SESSION",
        "--model",
        "codex-acp:gpt-5",
        "--effort",
        "default",
    ])
    .expect("switch pin parses");
}

/// The other half of a pin, on every line a model is chosen on: `--effort`
/// beside `--model`, and `@EFFORT` on an agent slot.
#[test]
fn an_effort_can_be_chosen_beside_every_model() {
    let Command::Goal {
        command: GoalCommand::Create { model, effort, .. },
    } = parse(&[
        "ariadne",
        "goal",
        "create",
        "--title",
        "Ship it",
        "--repo",
        "01REPO",
        "--model",
        "codex-acp:gpt-5.6-sol",
        "--effort",
        "xhigh",
    ])
    .command
    else {
        panic!("goal create")
    };
    assert_eq!(model, "codex-acp:gpt-5.6-sol");
    assert_eq!(effort.as_deref(), Some("xhigh"));

    let Command::Task {
        command: TaskCommand::Create { agents, .. },
    } = parse(&[
        "ariadne",
        "task",
        "create",
        "01GOAL",
        "--title",
        "Do it",
        "--agent",
        "develop:coding=claude-agent-acp:claude-opus-5@xhigh",
        "--agent",
        "review:code-review=codex-acp:gpt-5.6-sol@xhigh",
        "--agent",
        "merge=codex-acp:gpt-5.6-luna",
    ])
    .command
    else {
        panic!("task create")
    };
    assert_eq!(
        agents
            .iter()
            .map(|a| (
                a.step.as_deref().unwrap(),
                a.model.as_str(),
                a.effort.as_deref()
            ))
            .collect::<Vec<_>>(),
        [
            ("develop", "claude-agent-acp:claude-opus-5", Some("xhigh")),
            ("review", "codex-acp:gpt-5.6-sol", Some("xhigh")),
            ("merge", "codex-acp:gpt-5.6-luna", None),
        ],
        "an agent names its model, and the effort beside it where one was \
         chosen"
    );

    // An effort rides on the slot it belongs to; there is no `--effort` for
    // a task, since a task has as many models as its workflow has columns.
    assert!(try_parse(&["ariadne", "task", "update", "01TASK", "--effort", "ultra"]).is_err());
}

/// An effort is the model's to accept, and the daemon holds the catalogue —
/// so the only thing the line itself refuses is a slot with no effort after
/// its `@`.
#[test]
fn an_effort_that_says_nothing_is_a_usage_error() {
    let err = try_parse(&[
        "ariadne",
        "task",
        "update",
        "01TASK",
        "--agent",
        "develop=codex-acp:o3@ ",
    ])
    .map(|_| ())
    .expect_err("no effort at all")
    .to_string();
    assert!(err.contains("no effort was named"), "{err}");
    assert!(err.contains("ariadne models ls"), "{err}");

    // Which efforts a model takes is the daemon's answer, not this one's: an
    // effort no model of that agent runs at is still sent, and refused there.
    assert!(
        try_parse(&[
            "ariadne",
            "task",
            "update",
            "01TASK",
            "--agent",
            "develop=claude-agent-acp:claude-opus-5@ultra",
        ])
        .is_ok()
    );
}

/// A model does not say which agent runs it, so one that names no agent is
/// refused on the line it was typed on — with the spelling that would have
/// named one, never a request the daemon has to turn down.
#[test]
fn a_model_naming_no_agent_is_a_usage_error() {
    let lines: [&[&str]; 3] = [
        &[
            "ariadne",
            "goal",
            "create",
            "--title",
            "Ship it",
            "--repo",
            "01REPO",
            "--model",
            "gpt-5.3-codex",
        ],
        &[
            "ariadne",
            "task",
            "create",
            "01GOAL",
            "--title",
            "Do it",
            "--agent",
            "develop:coding=gpt-5.3-codex",
        ],
        &[
            "ariadne",
            "task",
            "update",
            "01TASK",
            "--agent",
            "review=gpt-5.3-codex",
        ],
    ];
    for argv in lines {
        let err = try_parse(argv)
            .map(|_| ())
            .expect_err("a model naming no agent")
            .to_string();
        assert!(err.contains("names no agent"), "{argv:?}: {err}");
        assert!(err.contains("`<agent>:gpt-5.3-codex`"), "{argv:?}: {err}");
    }

    // `default` is a word only an update takes: on a create it names no
    // agent either, since nothing is being handed back.
    assert!(
        try_parse(&[
            "ariadne", "goal", "create", "--title", "Ship it", "--repo", "01REPO", "--model",
            "default",
        ])
        .is_err()
    );
}

/// Which agents there are is the daemon's registry, which the line cannot
/// see: an agent id is sent as it was typed, and the daemon refuses one its
/// registry does not hold.
#[test]
fn an_agent_id_is_the_daemons_to_check() {
    assert!(
        try_parse(&[
            "ariadne",
            "task",
            "update",
            "01TASK",
            "--agent",
            "develop=llama:x"
        ])
        .is_ok(),
        "the line has no registry to check an agent against"
    );
}

/// An `--agent` slot that says half of what it means is a typo, and it is
/// refused where it was typed rather than sent to the daemon to be refused
/// there — with the form it accepts.
#[test]
fn an_agent_slot_that_names_no_real_agent_is_a_usage_error() {
    let refused = |spec: &str| {
        try_parse(&[
            "ariadne", "task", "create", "01GOAL", "--title", "Do it", "--agent", spec,
        ])
        .map(|_| ())
        .expect_err("an agent slot that says half of what it means")
        .to_string()
    };
    let err = refused("review:code-review=llama");
    assert!(err.contains("names no agent"), "{err}");
    assert!(refused("review:code-review=").contains("no model after the ="));
    assert!(refused("review=codex-acp:").contains("no model after the `:`"));
    // A column with no `=MODEL` at all is half a slot too, `@EFFORT` or not.
    let err = refused("review:code-review");
    assert!(err.contains("a model is required"), "{err}");
    let err = refused("review@high");
    assert!(err.contains("a model is required"), "{err}");
    // A model with no column is how a task with no workflow is staffed, so
    // `task create` takes it; `task update` still refuses it.
    assert!(
        try_parse(&[
            "ariadne",
            "task",
            "create",
            "--title",
            "Do it",
            "--repo",
            "r",
            "--agent",
            "=codex-acp:o3"
        ])
        .is_ok()
    );
    // And the half after the `@`, which the forms in the refusal spell out.
    let err = refused("review=codex-acp:o3@");
    assert!(err.contains("no effort was named"), "{err}");
    assert!(refused("review=@high").contains("STEP:SKILLS=MODEL@EFFORT"));
}

/// `--landing` and `--specification` reach `repo add` and `repo update`. A
/// command without one sends none, and a value that is not permitted is a
/// usage error that names the permitted ones.
#[test]
fn repo_add_and_update_take_the_two_options() {
    use ariadne_core::{Landing, SpecificationTool};

    let options = |argv: &[&str]| match parse(argv).command {
        Command::Repo {
            command:
                RepoCommand::Add {
                    landing,
                    specification,
                    ..
                }
                | RepoCommand::Update {
                    landing,
                    specification,
                    ..
                },
        } => (landing, specification),
        _ => panic!("repo add or update"),
    };
    for command in [["add", "/r"], ["update", "01R"]] {
        let argv = |rest: &[&'static str]| {
            let mut argv = vec!["ariadne", "repo", command[0], command[1]];
            argv.extend_from_slice(rest);
            argv
        };
        assert_eq!(
            options(&argv(&["--landing", "pr", "--specification", "openspec"])),
            (Some(Landing::Pr), Some(SpecificationTool::Openspec))
        );
        assert_eq!(
            options(&argv(&["--landing", "merge"])),
            (Some(Landing::Merge), None)
        );
        assert_eq!(options(&argv(&["--description", "text"])), (None, None));
        for (flag, value, permitted) in [
            ("--landing", "rebase", "merge, pr"),
            ("--specification", "none", "openspec"),
        ] {
            let error = Cli::try_parse_from(argv(&[flag, value]))
                .err()
                .expect("a value that is not permitted")
                .to_string();
            assert!(error.contains(permitted), "{error}");
        }
    }
}

/// A repository supplies the workflow for a new goal that leaves it out.
#[test]
fn a_repository_sets_the_default_workflow_for_new_goals() {
    let Command::Repo {
        command:
            RepoCommand::Add {
                path,
                branch,
                description,
                permission_mode,
                workflow,
                ..
            },
    } = parse(&[
        "ariadne",
        "repo",
        "add",
        "/tmp/repo",
        "--branch",
        "next",
        "--description",
        "the API",
        "--workflow",
        "by-request",
    ])
    .command
    else {
        panic!("repo add");
    };
    assert_eq!(path, "/tmp/repo");
    assert_eq!(branch.as_deref(), Some("next"));
    assert_eq!(description.as_deref(), Some("the API"));
    assert_eq!(permission_mode, None, "the daemon's `auto` stands in");
    assert_eq!(workflow.as_deref(), Some("by-request"));

    // The flags that used to say how landing works are gone, not ignored.
    for gone in [
        &["--default-landing", "pull-request"][..],
        &["--merge-strategy", "pull-request"][..],
        &["--landing-prompt", "Land it."][..],
        &["--landing-prompt-file", "brief.md"][..],
    ] {
        let mut argv = vec!["ariadne", "repo", "add", "/r"];
        argv.extend_from_slice(gone);
        assert!(try_parse(&argv).is_err(), "{gone:?} still parses");
    }
    for gone in [
        &["--default-landing", "merge"][..],
        &["--merge-strategy", "direct"][..],
        &["--reset-landing-prompt"][..],
    ] {
        let mut argv = vec!["ariadne", "repo", "update", "01REPO"];
        argv.extend_from_slice(gone);
        assert!(try_parse(&argv).is_err(), "{gone:?} still parses");
    }
    assert!(
        try_parse(&["ariadne", "repo", "prompt", "get", "01REPO"]).is_err(),
        "repo prompt still parses"
    );
}

#[test]
fn host_names_are_distinct_from_endpoints() {
    let cli = parse(&["ariadne", "--host", "build", "version"]);
    assert_eq!(cli.host.as_deref(), Some("build"));
    assert!(cli.endpoint.is_none());
    for value in [
        "/tmp/x.sock",
        "./socket",
        "~/.ariadne",
        "http://box",
        "https://box",
        "ssh://me@box",
        "box:7676",
        "127.0.0.1",
    ] {
        let error = try_parse(&["ariadne", "--host", value, "version"])
            .err()
            .unwrap();
        assert!(error.to_string().contains("--endpoint"), "{value}: {error}");
    }
}

#[test]
fn host_help_names_local_a_host_name_and_all_for_reads() {
    let help = command().render_long_help().to_string();
    let (_, host) = help.split_once("--host").unwrap();
    let host = host.split("\n\n").next().unwrap();
    for named in ["local", "NAME", "host name", "all", "`all` is for reads"] {
        assert!(host.contains(named), "{named}: {host}");
    }
}

/// The flag keeps working where it is no longer advertised — hiding it is
/// about help text, not about breaking a command line that has it.
#[test]
fn a_hidden_format_flag_is_still_parsed() {
    assert_eq!(
        parse(&["ariadne", "attach", "--format", "json", "x"]).format,
        Format::Json
    );
    assert_eq!(
        parse(&["ariadne", "--format", "json", "attach", "x"]).format,
        Format::Json
    );
    assert_eq!(parse(&["ariadne", "attach", "x"]).format, Format::Table);
}

/// `attach` opens the full-screen console with no flag: the flag that hid
/// it is gone, and asking for it is an error.
#[test]
fn attach_opens_the_full_screen_console_with_no_flag() {
    assert!(matches!(
        parse(&["ariadne", "attach", "x"]).command,
        Command::Attach { .. }
    ));
    assert!(
        !command()
            .find_subcommand("attach")
            .unwrap()
            .get_arguments()
            .any(|arg| arg.get_id() == "full_screen")
    );
    assert!(try_parse(&["ariadne", "attach", "x", "--full-screen"]).is_err());
}

/// The flag list is replaced whole, so a line has to say how: name the
/// flags, clear them, or go back to the default — and never two of those.
#[test]
fn updating_an_agent_takes_flags_or_clear_or_reset_but_only_one() {
    let update = |args: &[&str]| {
        let mut argv = vec!["ariadne", "agent", "update", "claude-agent-acp"];
        argv.extend_from_slice(args);
        try_parse(&argv).is_ok()
    };
    assert!(!update(&[]), "nothing to do");
    assert!(update(&["--flag", "--verbose"]), "flags");
    assert!(update(&["--clear-flags"]), "--clear-flags");
    assert!(update(&["--reset"]), "--reset");
    assert!(
        !update(&["--flag", "--verbose", "--reset"]),
        "flags + reset"
    );
    assert!(!update(&["--flag", "--verbose", "--clear-flags"]), "both");
    assert!(!update(&["--clear-flags", "--reset"]), "clear + reset");
}

/// Every flag an agent takes starts with a dash, so a `--flag` value that
/// reads like a flag of clap's own has to reach the daemon as it was
/// typed — that is the whole point of the option.
#[test]
fn an_agent_flag_that_looks_like_a_flag_is_taken_as_it_is() {
    let Command::Agent {
        command: AgentCommand::Update { agent, flags, .. },
    } = parse(&[
        "ariadne",
        "agent",
        "update",
        "claude-agent-acp",
        "--flag",
        "--model-config",
        "--flag",
        "--verbose",
    ])
    .command
    else {
        panic!("agent update");
    };
    assert_eq!(agent, "claude-agent-acp");
    assert_eq!(flags, ["--model-config", "--verbose"]);
}

#[test]
fn refresh_reprobes_every_agent() {
    let cmd = built();
    assert!(advertises(&cmd, &["agent", "refresh"], "format"));
    assert!(long_help(&["agent", "refresh"]).contains("Reprobe every agent"));

    let Command::Agent {
        command: AgentCommand::Refresh,
    } = parse(&["ariadne", "agent", "refresh"]).command
    else {
        panic!("agent refresh");
    };
}

/// A skill is one document, so its lines are the four things one does to a
/// document plus the delete: `get` pipes it out, `set` writes it back from a
/// file or from stdin, `reset` puts a shipped one back, and each of them takes
/// the skill by name. `reset` and `rm` take the confirmation flag with them.
#[test]
fn a_skill_line_takes_the_skill_by_name() {
    let named = |command: SkillCommand| match command {
        SkillCommand::Inspect { name }
        | SkillCommand::Get { name }
        | SkillCommand::Create { name, .. }
        | SkillCommand::Set { name, .. }
        | SkillCommand::Reset { name, .. }
        | SkillCommand::Rm { name, .. } => name,
        SkillCommand::Ls => unreachable!("ls names no skill"),
    };
    for verb in ["inspect", "get", "reset", "rm"] {
        let Command::Skill { command } = parse(&["ariadne", "skill", verb, "coding"]).command
        else {
            panic!("skill {verb}");
        };
        assert_eq!(named(command), "coding");
    }

    // The document comes from a file, or from stdin where none is named.
    let Command::Skill {
        command: SkillCommand::Set { name, file },
    } = parse(&["ariadne", "skill", "set", "coding", "--file", "/tmp/c.md"]).command
    else {
        panic!("skill set");
    };
    assert_eq!(name, "coding");
    assert_eq!(file, Some(PathBuf::from("/tmp/c.md")));

    let Command::Skill {
        command: SkillCommand::Set { file, .. },
    } = parse(&["ariadne", "skill", "set", "coding"]).command
    else {
        panic!("skill set from stdin");
    };
    assert_eq!(file, None, "no file named is stdin");

    let Command::Skill {
        command: SkillCommand::Reset { yes, .. },
    } = parse(&["ariadne", "skill", "reset", "coding", "-y"]).command
    else {
        panic!("skill reset");
    };
    assert!(yes);

    let Command::Skill {
        command: SkillCommand::Rm { yes, .. },
    } = parse(&["ariadne", "skill", "rm", "mine", "--yes"]).command
    else {
        panic!("skill rm");
    };
    assert!(yes);
}

/// A workflow is one document, so its lines are the same shape a skill's
/// are, plus `check`: `show` prints it, `create` and `update` write it from a
/// file or from stdin, `reset` puts a shipped one back, `rm` deletes one of
/// your own, and `check` parses a draft without saving it. Every verb takes
/// the workflow by name except `check`, which takes none — it parses what it
/// is handed rather than anything already saved.
#[test]
fn every_workflow_verb_parses_and_is_classified() {
    let named = |command: WorkflowCommand| match command {
        WorkflowCommand::Show { name }
        | WorkflowCommand::Create { name, .. }
        | WorkflowCommand::Update { name, .. }
        | WorkflowCommand::Reset { name, .. }
        | WorkflowCommand::Rm { name, .. } => Some(name),
        WorkflowCommand::Ls | WorkflowCommand::Check { .. } => None,
    };
    for verb in ["show", "reset", "rm"] {
        let Command::Workflow { command } =
            parse(&["ariadne", "workflow", verb, "develop-review-land"]).command
        else {
            panic!("workflow {verb}");
        };
        assert_eq!(named(command), Some("develop-review-land".to_string()));
    }

    let Command::Workflow {
        command: WorkflowCommand::Create { name, file },
    } = parse(&[
        "ariadne",
        "workflow",
        "create",
        "mine",
        "--file",
        "/tmp/mine.md",
    ])
    .command
    else {
        panic!("workflow create");
    };
    assert_eq!(name, "mine");
    assert_eq!(file, Some(PathBuf::from("/tmp/mine.md")));

    let Command::Workflow {
        command: WorkflowCommand::Update { file, .. },
    } = parse(&["ariadne", "workflow", "update", "mine"]).command
    else {
        panic!("workflow update from stdin");
    };
    assert_eq!(file, None, "no file named is stdin");

    let Command::Workflow {
        command: WorkflowCommand::Check { file },
    } = parse(&["ariadne", "workflow", "check", "--file", "/tmp/draft.md"]).command
    else {
        panic!("workflow check");
    };
    assert_eq!(file, Some(PathBuf::from("/tmp/draft.md")));

    let Command::Workflow {
        command: WorkflowCommand::Reset { yes, .. },
    } = parse(&["ariadne", "workflow", "reset", "mine", "-y"]).command
    else {
        panic!("workflow reset");
    };
    assert!(yes);

    let Command::Workflow {
        command: WorkflowCommand::Rm { yes, .. },
    } = parse(&["ariadne", "workflow", "rm", "mine", "--yes"]).command
    else {
        panic!("workflow rm");
    };
    assert!(yes);

    assert!(matches!(
        parse(&["ariadne", "workflow", "ls"]).command,
        Command::Workflow {
            command: WorkflowCommand::Ls
        }
    ));
}

#[test]
fn every_dashboard_verb_parses() {
    let Command::Dashboard {
        command: DashboardCommand::Set { name, file },
    } = parse(&["ariadne", "dashboard", "set", "mine", "dash.json"]).command
    else {
        panic!("dashboard set");
    };
    assert_eq!(name, "mine");
    assert_eq!(file, PathBuf::from("dash.json"));
    for verb in ["ls", "get", "reset", "rm"] {
        let args = if verb == "ls" {
            vec!["ariadne", "dashboard", verb]
        } else {
            vec!["ariadne", "dashboard", verb, "default"]
        };
        assert!(matches!(parse(&args).command, Command::Dashboard { .. }));
    }
}

/// The daemon group is about one home, so `--home` is the group's: it reaches
/// every subcommand under it, wherever on the line it is typed.
#[test]
fn the_daemon_group_takes_one_home_for_all_of_it() {
    let home = |argv: &[&str]| {
        let Command::Daemon { home, .. } = parse(argv).command else {
            panic!("daemon");
        };
        home
    };
    let scratch = Some(PathBuf::from("/scratch"));
    assert_eq!(
        home(&["ariadne", "daemon", "--home", "/scratch", "stop"]),
        scratch
    );
    assert_eq!(
        home(&["ariadne", "daemon", "stop", "--home", "/scratch"]),
        scratch
    );
    assert_eq!(
        home(&["ariadne", "daemon", "--home", "/scratch", "start"]),
        scratch
    );
    assert_eq!(
        home(&["ariadne", "daemon", "restart", "--home", "/scratch"]),
        scratch
    );
    assert_eq!(
        home(&["ariadne", "daemon", "logs", "--home", "/scratch"]),
        scratch
    );
    assert_eq!(home(&["ariadne", "daemon", "status"]), None);
}

/// Stopping is over when the daemon is gone, so both commands that wait carry
/// the same bound on the wait — ten seconds unless the caller says otherwise.
#[test]
fn stopping_and_restarting_wait_for_a_bounded_time() {
    let timeout = |argv: &[&str]| {
        let Command::Daemon { command, .. } = parse(argv).command else {
            panic!("daemon");
        };
        match command {
            DaemonCommand::Stop { timeout } | DaemonCommand::Restart { timeout } => timeout,
            _ => panic!("stop or restart"),
        }
    };
    assert_eq!(timeout(&["ariadne", "daemon", "stop"]), STOP_TIMEOUT);
    assert_eq!(timeout(&["ariadne", "daemon", "restart"]), STOP_TIMEOUT);
    assert_eq!(
        timeout(&["ariadne", "daemon", "stop", "--timeout", "30"]),
        30
    );
    assert!(
        try_parse(&["ariadne", "daemon", "stop", "--timeout", "soon"]).is_err(),
        "a wait is a number of seconds"
    );
}

/// `session send` is the CLI's half of the UI's console: an id and the text
/// to send.
#[test]
fn session_send_takes_an_id_and_the_text_to_send() {
    let Command::Session {
        command: SessionCommand::Send { id, text },
    } = parse(&["ariadne", "session", "send", "01SESS", "make it green"]).command
    else {
        panic!("session send");
    };
    assert_eq!((id.as_str(), text.as_str()), ("01SESS", "make it green"));
    assert!(
        try_parse(&["ariadne", "session", "send", "01SESS"]).is_err(),
        "there is nothing to send"
    );
}

/// The attention filter is the daemon's own, and a flag that is not given is
/// no filter at all.
#[test]
fn session_ls_filters_on_attention() {
    let attention = |argv: &[&str]| {
        let Command::Session {
            command: SessionCommand::Ls { attention, .. },
        } = parse(argv).command
        else {
            panic!("session ls");
        };
        attention
    };
    assert!(attention(&["ariadne", "session", "ls", "--attention"]));
    assert!(!attention(&["ariadne", "session", "ls"]));
}

/// `models ls` narrows to an agent CLI in the spelling the daemon reads, and
/// the hyphenated one a shell tends to type names the same CLI.
#[test]
fn models_ls_takes_an_agent_to_narrow_the_catalogue() {
    let agent = |argv: &[&str]| {
        let Command::Models {
            command: ModelsCommand::Ls { agent, .. },
        } = parse(argv).command
        else {
            panic!("models ls");
        };
        agent
    };
    assert_eq!(agent(&["ariadne", "models", "ls"]), None);
    assert_eq!(
        agent(&["ariadne", "models", "ls", "--agent", "claude-agent-acp"]).as_deref(),
        Some("claude-agent-acp")
    );
}

/// `models show` takes a model in the same spelling `--model` does, and
/// refuses the same way `--model` would.
#[test]
fn models_show_takes_a_model_in_the_spelling_dash_dash_model_takes() {
    let model = |argv: &[&str]| {
        let Command::Models {
            command: ModelsCommand::Show { model },
        } = parse(argv).command
        else {
            panic!("models show");
        };
        model
    };
    assert_eq!(
        model(&["ariadne", "models", "show", "codex-acp:gpt-5.6-luna"]),
        "codex-acp:gpt-5.6-luna"
    );
    // The catalog has no bare-agent entry, so a bare agent is refused the
    // way `--model` refuses it.
    let Err(err) = try_parse(&["ariadne", "models", "show", "codex-acp"]) else {
        panic!("a bare agent names no model");
    };
    assert!(err.to_string().contains("names no agent"), "{err}");
}

/// `models rank` takes each of the ranks, and `--clear` in place of one.
#[test]
fn models_rank_takes_each_of_the_ranks_or_clears_it() {
    let rank = |argv: &[&str]| {
        let Command::Models {
            command: ModelsCommand::Rank { rank, clear, .. },
        } = parse(argv).command
        else {
            panic!("models rank");
        };
        (rank, clear)
    };
    for word in ["flagship", "frontier", "balanced", "fast", "local"] {
        let (parsed, clear) = rank(&["ariadne", "models", "rank", "codex-acp:o3", word]);
        assert_eq!(
            parsed.map(|r| r.as_str().to_string()).as_deref(),
            Some(word)
        );
        assert!(!clear, "{word}");
    }
    let (parsed, clear) = rank(&["ariadne", "models", "rank", "codex-acp:o3", "--clear"]);
    assert_eq!(parsed, None);
    assert!(clear);
}

/// A rank word that is not a rank is refused by name, and the refusal
/// lists what would have worked. Naming neither a rank nor `--clear` is
/// refused too: there is nothing to set the model to.
#[test]
fn models_rank_refuses_an_unknown_word_and_naming_neither_rank_nor_clear() {
    let Err(err) = try_parse(&["ariadne", "models", "rank", "codex-acp:o3", "urgent"]) else {
        panic!("not one of the ranks");
    };
    let err = err.to_string();
    for word in ["flagship", "frontier", "balanced", "fast", "local"] {
        assert!(err.contains(word), "{err}");
    }

    let Err(err) = try_parse(&["ariadne", "models", "rank", "codex-acp:o3"]) else {
        panic!("names neither a rank nor --clear");
    };
    assert!(err.to_string().contains("required"), "{err}");
}

/// Every AI permissions verb parses, `set` included with each flag it takes.
#[test]
fn every_permissions_verb_parses() {
    let Command::Permissions {
        command: PermissionsCommand::Ai(AiPermissionsCommand::Show),
    } = parse(&["ariadne", "permissions", "ai", "show"]).command
    else {
        panic!("permissions ai show");
    };

    let Command::Permissions {
        command: PermissionsCommand::Ai(AiPermissionsCommand::Enable),
    } = parse(&["ariadne", "permissions", "ai", "enable"]).command
    else {
        panic!("permissions ai enable");
    };

    let Command::Permissions {
        command: PermissionsCommand::Ai(AiPermissionsCommand::Disable),
    } = parse(&["ariadne", "permissions", "ai", "disable"]).command
    else {
        panic!("permissions ai disable");
    };

    let Command::Permissions {
        command:
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                gateway,
                model,
                use_default: _,
                allow_threshold,
                deny_threshold,
            }),
    } = parse(&[
        "ariadne",
        "permissions",
        "ai",
        "set",
        "--gateway",
        "omlx",
        "--model",
        "d3-ultra",
        "--allow-threshold",
        "0.2",
        "--deny-threshold",
        "0.8",
    ])
    .command
    else {
        panic!("permissions ai set");
    };
    assert_eq!(gateway.as_deref(), Some("omlx"));
    assert_eq!(model.as_deref(), Some("d3-ultra"));
    assert_eq!(allow_threshold, Some(0.2));
    assert_eq!(deny_threshold, Some(0.8));

    let Command::Permissions {
        command:
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                use_default: true, ..
            }),
    } = parse(&["ariadne", "permissions", "ai", "set", "--use-default"]).command
    else {
        panic!("permissions ai set --use-default");
    };
    for own in ["--gateway", "--model"] {
        assert!(
            Cli::try_parse_from([
                "ariadne",
                "permissions",
                "ai",
                "set",
                "--use-default",
                own,
                "x"
            ])
            .is_err(),
            "--use-default takes no {own}"
        );
    }

    let Command::Permissions {
        command:
            PermissionsCommand::Ai(AiPermissionsCommand::Test {
                tool,
                kind,
                input,
                options,
                locations,
                workspace,
            }),
    } = parse(&[
        "ariadne",
        "permissions",
        "ai",
        "test",
        "--tool",
        "Read /Users/user/notes/a.md",
        "--kind",
        "read",
        "--input",
        "{\"file_path\":\"/Users/user/notes/a.md\"}",
        "--option",
        "Yes",
        "--option",
        "No",
        "--location",
        "/Users/user/notes/a.md",
        "--location",
        "/Users/user/notes/b.md",
        "--workspace",
        "/Users/user/.ariadne/worktrees/goal/task",
    ])
    .command
    else {
        panic!("permissions ai test");
    };
    assert_eq!(tool, "Read /Users/user/notes/a.md");
    assert_eq!(kind.as_deref(), Some("read"));
    assert_eq!(
        input,
        serde_json::json!({"file_path":"/Users/user/notes/a.md"})
    );
    assert_eq!(options, ["Yes", "No"]);
    assert_eq!(
        locations,
        ["/Users/user/notes/a.md", "/Users/user/notes/b.md"]
    );
    assert_eq!(
        workspace.as_deref(),
        Some("/Users/user/.ariadne/worktrees/goal/task")
    );
}

/// `set` with nothing to change is refused: there is nothing to send.
#[test]
fn permissions_set_with_no_flag_is_a_usage_error() {
    assert!(try_parse(&["ariadne", "permissions", "ai", "set"]).is_err());
}

#[test]
fn every_learned_permissions_verb_parses_and_add_and_edit_are_gone() {
    assert!(matches!(
        parse(&[
            "ariadne",
            "permissions",
            "learned",
            "list",
            "--repo",
            "/tmp/repo"
        ])
        .command,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::List { repo: Some(_) })
        }
    ));
    assert!(matches!(
        parse(&["ariadne", "permissions", "learned", "show", "row"]).command,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::Show { .. })
        }
    ));
    assert!(matches!(
        parse(&["ariadne", "permissions", "learned", "rm", "row"]).command,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::Rm { .. })
        }
    ));
    for gone in [
        &[
            "ariadne",
            "permissions",
            "learned",
            "add",
            "--repo",
            "repo",
            "--tool",
            "Bash",
        ][..],
        &[
            "ariadne",
            "permissions",
            "learned",
            "edit",
            "row",
            "--tool",
            "Shell",
        ][..],
    ] {
        assert!(try_parse(gone).is_err(), "{gone:?}");
    }
}

/// `scope` parses either word a row can be widened or narrowed to, and
/// refuses any other value locally, before anything is sent.
#[test]
fn permissions_learned_scope_parses_and_refuses_a_bad_value_locally() {
    assert!(matches!(
        parse(&["ariadne", "permissions", "learned", "scope", "row", "all"]).command,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::Scope {
                scope: ariadne_api::permissions::LearnedPermissionScope::All,
                ..
            })
        }
    ));
    assert!(matches!(
        parse(&[
            "ariadne",
            "permissions",
            "learned",
            "scope",
            "row",
            "repository"
        ])
        .command,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::Scope {
                scope: ariadne_api::permissions::LearnedPermissionScope::Repository,
                ..
            })
        }
    ));
    let Err(err) = try_parse(&[
        "ariadne",
        "permissions",
        "learned",
        "scope",
        "row",
        "global",
    ]) else {
        panic!("global is not a scope");
    };
    assert!(err.to_string().contains("repository or all"), "{err}");
}

#[test]
fn permissions_group_prints_help_and_refuses_the_old_flat_commands() {
    let Err(err) = try_parse(&["ariadne", "permissions"]) else {
        panic!("permissions must print help rather than parse")
    };
    assert!(
        err.to_string().contains("Manage the AI permission model"),
        "{err}"
    );
    assert!(try_parse(&["ariadne", "permissions", "show"]).is_err());
}

/// Thresholds outside 0 to 1 are refused before anything is sent, in the same
/// words the daemon would refuse them in — a round trip is not needed to know
/// 0 to 1 from a typo.
#[test]
fn permissions_set_refuses_a_bad_threshold_locally() {
    for flag in ["--allow-threshold", "--deny-threshold"] {
        let Err(err) = try_parse(&["ariadne", "permissions", "ai", "set", flag, "1.5"]) else {
            panic!("1.5 is out of range");
        };
        assert!(err.to_string().contains("between 0 and 1"), "{err}");
    }
}

/// The verbs and flags of the retired model install are gone, not ignored.
#[test]
fn the_verbs_and_flags_of_the_model_install_are_gone() {
    for args in [
        &["refresh"][..],
        &["enable", "--wait"],
        &["set", "--flavour", "9b"],
        &["set", "--device", "cpu"],
        &["set", "--default-thresholds"],
    ] {
        let line = [&["ariadne", "permissions", "ai"], args].concat();
        assert!(try_parse(&line).is_err(), "{line:?}");
    }
}

#[test]
fn permissions_test_refuses_bad_json_locally() {
    let Err(err) = try_parse(&[
        "ariadne",
        "permissions",
        "ai",
        "test",
        "--tool",
        "Bash",
        "--input",
        "not json",
    ]) else {
        panic!("invalid JSON parsed");
    };
    assert!(err.to_string().contains("valid JSON"), "{err}");
}

/// `ai` is a real value of the same enum `learn` and `ask` are, so it parses
/// on `repo add` the way they always have.
#[test]
fn repo_add_permission_mode_ai_parses() {
    let Command::Repo {
        command: RepoCommand::Add {
            permission_mode, ..
        },
    } = parse(&["ariadne", "repo", "add", "/r", "--permission-mode", "ai"]).command
    else {
        panic!("repo add");
    };
    assert_eq!(permission_mode, Some(PermissionMode::Ai));
}

fn parse(argv: &[&str]) -> Cli {
    Cli::from_arg_matches(&command().get_matches_from(argv)).expect("parse")
}

fn try_parse(argv: &[&str]) -> Result<Cli, clap::Error> {
    Cli::from_arg_matches(&command().try_get_matches_from(argv)?)
}

/// Every runnable command in the tree, sorted, as `"task ls"` —
/// hidden ones included, clap's generated `help` left out.
fn leaf_paths() -> Vec<String> {
    fn walk(cmd: &clap::Command, prefix: &str, out: &mut Vec<String>) {
        let mut leaf = true;
        for sub in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
            leaf = false;
            let path = match prefix {
                "" => sub.get_name().to_string(),
                _ => format!("{prefix} {}", sub.get_name()),
            };
            walk(sub, &path, out);
        }
        // A command with subcommands is a grouping and not run on its own —
        // unless it takes an argument of its own too, as `completions
        // <SHELL>` does next to `completions install`.
        let runs_itself = leaf || cmd.get_positionals().next().is_some() || prefix == "attention";
        if runs_itself && !prefix.is_empty() {
            out.push(prefix.to_string());
        }
    }
    let mut cmd = command();
    cmd.build();
    let mut out = Vec::new();
    walk(&cmd, "", &mut out);
    out.sort();
    out
}

/// One help screen as `--help` renders it (`[]` = `ariadne --help`).
fn long_help(path: &[&str]) -> String {
    let mut cmd = command();
    cmd.build();
    let mut screen = &mut cmd;
    for name in path {
        screen = screen.find_subcommand_mut(name).expect("subcommand");
    }
    screen.render_long_help().to_string()
}

/// The built command at `path` (`[]` = `ariadne` itself).
fn subcommand(path: &[&str]) -> clap::Command {
    let mut cmd = command();
    cmd.build();
    let mut found = &cmd;
    for name in path {
        found = found.find_subcommand(name).expect("subcommand");
    }
    found.clone()
}

/// The whole tree, built: globals only reach the subcommands once it is.
/// Building it is the expensive half, so a test that asks about every leaf
/// builds it once.
fn built() -> clap::Command {
    let mut cmd = command();
    cmd.build();
    cmd
}

/// Whether the global argument `id` shows up in that subcommand's help.
fn advertises(cmd: &clap::Command, path: &[&str], id: &str) -> bool {
    let mut sub = cmd;
    for name in path {
        sub = sub.find_subcommand(name).expect("subcommand");
    }
    sub.get_arguments()
        .any(|a| a.get_id() == id && !a.is_hide_set())
}

/// `ariadne query` accepts instant and range-query flags.
#[test]
fn query_takes_instant_and_range_flags() {
    let Command::Query {
        expr,
        at,
        since,
        step,
    } = parse(&["ariadne", "query", "up", "--at", "2026-01-01T00:00:00Z"]).command
    else {
        panic!("query");
    };
    assert_eq!(expr, "up");
    assert_eq!(at.as_deref(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(since, None);
    assert_eq!(step, None);

    let Command::Query { since, step, .. } =
        parse(&["ariadne", "query", "up", "--since", "24h", "--step", "30s"]).command
    else {
        panic!("range query");
    };
    assert_eq!(since.as_deref(), Some("24h"));
    assert_eq!(step.as_deref(), Some("30s"));
}

#[test]
fn query_refuses_at_with_since_and_step_without_since() {
    assert!(try_parse(&["ariadne", "query", "up", "--at", "1h", "--since", "2h"]).is_err());
    assert!(try_parse(&["ariadne", "query", "up", "--step", "30s"]).is_err());
}

#[test]
fn removed_session_commands_and_options_are_refused() {
    for args in [
        vec!["ariadne", "session", "new"],
        vec!["ariadne", "session", "ls", "--kind", "ariadne"],
        vec!["ariadne", "session", "ls", "--refresh"],
        vec!["ariadne", "attach", "session-id", "--agent", "codex-acp"],
    ] {
        assert!(try_parse(&args).is_err(), "{args:?}");
    }
}

#[test]
fn attention_supports_listing_watch_and_individual_dismissal() {
    assert!(matches!(
        parse(&["ariadne", "attention"]).command,
        Command::Attention {
            command: None,
            watch: false
        }
    ));
    assert!(matches!(
        parse(&["ariadne", "attention", "--watch"]).command,
        Command::Attention {
            command: None,
            watch: true
        }
    ));
    assert!(
        matches!(parse(&["ariadne", "attention", "dismiss", "agent_request:one"]).command,
        Command::Attention { command: Some(AttentionCommand::Dismiss { item_id }), .. } if item_id == "agent_request:one")
    );
}

/// `command-line-interface`, "Colors of a host": the colour flag takes the
/// eight `HostColor` values and offers them to shell completion.
#[test]
fn the_host_colour_flag_offers_exactly_the_eight_host_colours() {
    let cmd = built();
    let add = cmd
        .find_subcommand("host")
        .and_then(|host| host.find_subcommand("add"))
        .unwrap();
    let arg = add
        .get_arguments()
        .find(|a| a.get_id() == "host_color")
        .unwrap();
    let offered: Vec<String> = arg
        .get_value_parser()
        .possible_values()
        .unwrap()
        .map(|v| v.get_name().to_owned())
        .collect();
    assert_eq!(offered.len(), 8);
    for name in offered {
        let color: ariadne_api::hosts::HostColor =
            serde_json::from_value(serde_json::Value::String(name.clone())).unwrap();
        assert_eq!(serde_json::to_value(color).unwrap(), name);
    }
}

#[test]
fn goal_and_standalone_task_titles_are_optional_but_goal_task_titles_are_required() {
    let Command::Goal {
        command: GoalCommand::Create { title, .. },
    } = parse(&[
        "ariadne",
        "goal",
        "create",
        "--model",
        "stub:model",
        "--repo",
        "01REPO",
        "-d",
        "Plan from this description",
    ])
    .command
    else {
        panic!("goal create")
    };
    assert!(title.is_none());
    let Command::Task {
        command: TaskCommand::Create { goal, title, .. },
    } = parse(&[
        "ariadne",
        "task",
        "create",
        "--repo",
        "01REPO",
        "--agent",
        "=stub:model",
        "-d",
        "Work from this description",
    ])
    .command
    else {
        panic!("task create")
    };
    assert!(goal.is_none());
    assert!(title.is_none());
    let error = try_parse(&[
        "ariadne",
        "task",
        "create",
        "01GOAL",
        "--agent",
        "develop=stub:model",
    ])
    .err()
    .expect("a goal task needs a title");
    assert_eq!(
        error.kind(),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert!(error.to_string().contains("--title"));
}
