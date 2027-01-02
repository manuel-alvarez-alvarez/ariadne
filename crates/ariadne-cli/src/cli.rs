//! The command tree: every command, flag and argument `ariadne` accepts.

use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};

pub(crate) mod values;

use crate::commands::agent::AgentCommand;
use crate::commands::ai_gateway::AiGatewayCommand;
use crate::commands::completions::CompletionsCommand;
use crate::commands::dashboard::DashboardCommand;
use crate::commands::goal::GoalCommand;
use crate::commands::issue::IssueCommand;
use crate::commands::models::ModelsCommand;
use crate::commands::permissions::PermissionsCommand;
use crate::commands::repo::RepoCommand;
use crate::commands::session::SessionCommand;
use crate::commands::skill::SkillCommand;
use crate::commands::task::TaskCommand;
use crate::commands::workflow::WorkflowCommand;
use crate::output::{ColorChoice, Format};

/// Where the two flags every command takes are listed. They belong to no
/// command in particular, so they are not filed under any command's options.
pub(crate) const GLOBAL: &str = "Global options";

/// What `ariadne --help` ends with: the first goal, start to finish, as the
/// README's quick start runs it.
const EXAMPLES: &str = "\
Examples:
  ariadne daemon start                     # the daemon everything else talks to
  ariadne repo add ~/projects/api          # register a checkout to work in
  ariadne goal create --title \"Add rate limiting\" --repo ~/projects/api
  ariadne goal attach <goal-id>            # agree the plan with the orchestrator
  ariadne attention                        # what is waiting for you, every goal
  ariadne task ls --goal <goal-id>         # the tasks it was broken into
  ariadne attach <id>                      # a session, task or goal id
";
const QUERY_EXAMPLES: &str = "Examples:\n  ariadne query 'sum by (seat) (ariadne_tokens_total)'\n  ariadne query 'rate(ariadne_tokens_total[5m])' --since 6h --step 1m\n  ariadne query up --at 2026-01-01T10:00:00Z --format json";
const AI_GATEWAY_EXAMPLES: &str = "Examples:\n  ariadne ai-gateway ls\n  ariadne ai-gateway add omlx --base-url http://127.0.0.1:8000/v1\n  ariadne ai-gateway models omlx\n  ariadne ai-gateway coding add omlx qwen3-coder";
const DASHBOARD_EXAMPLES: &str = "Examples:\n  ariadne dashboard ls\n  ariadne dashboard get default\n  ariadne dashboard set mine dashboard.json";

/// What each group's help ends with: what that group is most often asked to
/// do, in the spelling it takes today.
const DAEMON_EXAMPLES: &str = "\
Examples:
  ariadne daemon start                     # or --home <dir> for another home
  ariadne daemon status                    # and which service manages it
  ariadne daemon logs --follow
  ariadne daemon restart
  ariadne daemon stop
";

const AGENT_EXAMPLES: &str = "\
Examples:
  ariadne agent ls                         # the flags every agent is launched with
  ariadne agent refresh                    # reprobe every ACP agent
  ariadne agent update codex-acp --flag --verbose
  ariadne agent update codex-acp --reset   # back to what Ariadne ships
";

const SKILL_EXAMPLES: &str = "\
Examples:
  ariadne skill ls                              # every skill, shipped and yours
  ariadne skill inspect code-review
  ariadne skill get coding > coding.md          # pipe it out, edit, pipe it back
  ariadne skill set coding --file coding.md
  ariadne skill reset coding                    # back to the one Ariadne ships
  ariadne skill create api-design --file api-design.md
";

const WORKFLOW_EXAMPLES: &str = "\
Examples:
  ariadne workflow ls                           # every workflow, shipped and yours
  ariadne workflow show develop-review-land
  ariadne workflow check --file draft.md        # read it back, or the line it breaks on
  ariadne workflow create my-workflow --file draft.md
  ariadne workflow update my-workflow --file draft.md
  ariadne workflow reset develop-review-land   # back to the one Ariadne ships
";

const REPO_EXAMPLES: &str = "\
Examples:
  ariadne repo add ~/projects/api --description \"the public API\"
  ariadne repo add ~/projects/ui --branch next
  ariadne repo ls
  ariadne repo update <repo-id> --branch main
";

const PERMISSIONS_EXAMPLES: &str = "\
Examples:
  ariadne permissions ai set --gateway omlx --model d3-ultra
  ariadne permissions ai enable                # turn the AI permission model on
  ariadne permissions ai show                  # settings, and whether the model can answer
  ariadne permissions ai set --allow-threshold 0.2 --deny-threshold 0.8
  ariadne permissions ai test --tool 'Read /etc/hosts' --kind read --input '{\"file_path\":\"/etc/hosts\"}' --location /etc/hosts --workspace .
  ariadne permissions ai disable
";

const GOAL_EXAMPLES: &str = "\
Examples:
  ariadne goal create --title \"Add rate limiting\" --repo ~/projects/api
  ariadne goal ls --status planning,active
  ariadne goal attach <goal-id>            # the orchestrator's console
  ariadne goal inspect <goal-id>
";

const TASK_EXAMPLES: &str = "\
Examples:
  ariadne task ls --goal <goal-id>
  ariadne task ls --status in-progress,failed
  ariadne task inspect <task-id>           # and: diff, history
  ariadne task attach <task-id>            # the current column's console
  ariadne task attach <task-id> --step review
";

const SESSION_EXAMPLES: &str = "\
Examples:
  ariadne session ls                       # recent Ariadne sessions
  ariadne session ls --all --goal <goal-id>
  ariadne session ls --agent codex-acp --since 2026-09-01
  ariadne session ls --cursor <token>
  ariadne session logs <session-id>        # its transcript so far
  ariadne session resume <session-id>      # new agent process, same conversation
  ariadne session kill <session-id>
";

/// What `ariadne attach --help` ends with.
const ATTACH_EXAMPLES: &str = "\
Examples:
  ariadne attach <goal-id>                 # the goal's orchestrator
  ariadne attach <task-id>                 # the agent of the task's current column
  ariadne task attach <task-id> --step review   # one column's agent instead
  ariadne attach <session-id>              # that one session
";

/// What a failed command exits with, for whoever is reading the code rather
/// than the line. The codes themselves are [`crate::error::Exit`]; this is the
/// only place they are spelled out for a user, so the two must not drift.
const EXIT_CODES: &str = "\
Exit codes:
  0  it worked
  1  it did not, and nothing below says why
  2  the command as typed cannot be run: a bad argument, an id that names
     several things, or something irreversible refused without --yes
  3  nothing answered at the daemon endpoint
  4  no goal, task, session, repository or skill of that name
  5  the daemon refused: the thing is not in a state that allows it";

#[derive(Parser)]
#[command(
    name = "ariadne",
    version,
    about = "Coding-agent orchestrator CLI",
    long_about = "Coding-agent orchestrator CLI.\n\n\
        Every command here asks the ariadned daemon for something. It plans a \
        goal with an orchestrator agent and steps each task through the \
        columns of its workflow, one agent per column, in one worktree from \
        the first commit to the end. Each of them is an ACP agent the daemon \
        drives, with a console `ariadne attach` drops you into, and `ariadne \
        attention` is what says which of them is waiting for you.",
    after_help = format!("{EXAMPLES}\n{EXIT_CODES}")
)]
pub(crate) struct Cli {
    /// Daemon endpoint: unix socket path or http://host:port
    // No `env =`: the environment is read where the endpoint is resolved
    // (`Client::resolve`), so no help screen carries the value this shell
    // happens to have, and no usage line reads as though the flag were
    // required.
    #[arg(
        long,
        global = true,
        help_heading = GLOBAL,
        long_help = "Daemon endpoint: a unix socket path, or an http://host:port URL where \
            the daemon has a TCP listener.\n\n\
            Resolved in this order: this flag, $ARIADNE_ENDPOINT, $ARIADNE_SOCKET \
            (the older name for it), then the socket of the ariadne home — \
            $ARIADNE_HOME or ~/.ariadne — as that home's config.toml names it."
    )]
    pub endpoint: Option<String>,

    /// Run on `local`, a configured host name, or `all` (for reads only)
    #[arg(long, global = true, help_heading = GLOBAL, value_parser = host_name,
        value_name = "local|NAME|all",
        long_help = "Run on `local` (the daemon the endpoint names), on a host name from \
            `ariadne host ls`, or on `all` hosts. `all` is for reads: lists, reads and \
            streams. A write runs on one host.",
        add = clap_complete::engine::ArgValueCandidates::new(crate::complete::host_names))]
    pub host: Option<String>,

    /// Output format
    #[arg(
        long,
        global = true,
        value_enum,
        default_value = "table",
        help_heading = GLOBAL
    )]
    pub format: Format,

    /// When to colour: auto (a terminal, unless NO_COLOR), always, never
    ///
    /// Colour is never the only signal: a status carries a glyph too, so the
    /// same table reads through a pipe, through NO_COLOR and to a
    /// colour-blind eye. The set is ● running, ○ pending or idle, ✓ done
    /// (finished, completed, exited) or ok, ✗ failed or cancelled, ? waiting on
    /// you, ! a warning worth a look.
    #[arg(
        long,
        global = true,
        value_enum,
        default_value = "auto",
        value_name = "WHEN",
        help_heading = GLOBAL
    )]
    pub color: ColorChoice,

    /// Print cells in full instead of cutting them to the column width
    #[arg(long, global = true, help_heading = GLOBAL)]
    pub no_trunc: bool,

    /// Print one id per line and nothing else, ready to pipe
    #[arg(short, long, global = true, help_heading = GLOBAL)]
    pub quiet: bool,

    /// Print every column, instead of dropping the least important ones to
    /// fit the terminal
    #[arg(
        short = 'o',
        long = "output",
        global = true,
        value_enum,
        default_value = "normal",
        value_name = "LAYOUT",
        help_heading = GLOBAL
    )]
    pub layout: Layout,

    /// Print exactly these columns, by header name, in this order
    #[arg(
        long,
        global = true,
        value_delimiter = ',',
        value_name = "A,B,C",
        help_heading = GLOBAL
    )]
    pub columns: Vec<String>,

    /// Print long output straight to stdout instead of through $PAGER
    #[arg(long, global = true, help_heading = GLOBAL)]
    pub no_pager: bool,

    #[command(subcommand)]
    pub command: Command,
}

/// How much of a table to print: what fits the terminal, or all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Layout {
    /// Drop the least important columns until the row fits.
    Normal,
    /// Every column the table has, whatever the terminal's width.
    Wide,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List configured hosts
    Host {
        #[command(subcommand)]
        command: HostCommand,
    },
    /// Show client and daemon version
    Version,
    /// Check for or install a verified Ariadne release
    Update {
        #[command(subcommand)]
        command: UpdateCommand,
    },
    /// Check the installation: agents, tools, config, daemon and service
    ///
    /// Reports what this shell sees and what the daemon sees — they differ
    /// more often than one would like — and exits 1 when anything failed.
    Doctor,
    /// Print shell completions, or install them into your shell
    ///
    /// What is printed is the dynamic registration: a few lines the shell
    /// evaluates, which call `ariadne` back on every TAB — so task, goal and
    /// session ids, skill names and models are the ones the daemon has now,
    /// with their status and title beside them.
    ///
    /// Wire it up once, by hand:
    ///
    ///   bash   echo 'source <(COMPLETE=bash ariadne)' >> ~/.bashrc
    ///
    ///   zsh    echo 'source <(COMPLETE=zsh ariadne)' >> ~/.zshrc
    ///
    /// fish   ariadne completions fish >
    /// ~/.config/fish/completions/ariadne.fish
    ///
    /// or let `ariadne completions install` write the same thing for you.
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    Completions {
        /// Shell to print the registration for
        #[arg(value_name = "SHELL", required = true)]
        shell: Option<clap_complete::Shell>,
        /// Print the old static script instead: one snapshot of the command
        /// tree, with no live candidates in it, for somewhere a completion
        /// has to be a file
        #[arg(long = "static")]
        static_script: bool,
        #[command(subcommand)]
        command: Option<CompletionsCommand>,
    },
    /// Manage the ariadned daemon
    ///
    /// Every one of these is about the daemon of one home — its process, its
    /// pidfile and its socket all live in one — so `--home` is the group's and
    /// applies to all of them. Where a service manager holds that home's
    /// daemon (launchd, `systemd --user`), it is what start, stop and restart
    /// drive, and each says which command it used.
    #[command(after_help = DAEMON_EXAMPLES)]
    Daemon {
        /// Ariadne home directory (default: $ARIADNE_HOME or ~/.ariadne)
        #[arg(long, global = true)]
        home: Option<PathBuf>,
        #[command(subcommand)]
        command: DaemonCommand,
    },
    /// Manage the agents: the flags each one is launched with
    ///
    /// One entry per agent of the daemon's ACP registry, holding the flags
    /// every session of that agent is launched and resumed with, behind its
    /// registry command. `ariadne skill` is the other half: what an agent
    /// knows, this is the program it runs in.
    #[command(after_help = AGENT_EXAMPLES)]
    Agent {
        #[command(subcommand)]
        command: AgentCommand,
    },
    /// List what agents can be pinned to
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
    /// Evaluate a PromQL expression over the daemon's telemetry
    ///
    /// An instant query runs at now, or at --at. --since runs a range query
    /// from then to now, one point per --step. The table has a column per
    /// label of the result, then VALUE; a range adds TIME and one row per
    /// point. --format json prints the daemon's Prometheus answer whole.
    #[command(after_help = QUERY_EXAMPLES)]
    Query {
        /// PromQL expression
        expr: String,
        /// Evaluate at this RFC 3339 time, or this span before now (1h)
        #[arg(long, conflicts_with = "since")]
        at: Option<String>,
        /// Run a range query from this span before now (24h), or RFC 3339 time
        #[arg(long)]
        since: Option<String>,
        /// Range query resolution (30s); default: the span over 250
        #[arg(long, requires = "since")]
        step: Option<String>,
    },
    /// Manage agent skills
    ///
    /// A skill is one document telling a generic agent how to do one kind of
    /// work. Ariadne ships a catalog of them and you add your own; a task
    /// names them per agent, and a change here reaches every session started
    /// after it. A shipped skill is reset rather than deleted; one of yours is
    /// deleted rather than reset.
    #[command(after_help = SKILL_EXAMPLES)]
    Skill {
        #[command(subcommand)]
        command: SkillCommand,
    },
    /// Manage workflows
    ///
    /// A workflow is a linear kanban of columns that every task of a goal is
    /// stepped through, one agent per column, each column's gate saying what
    /// it hands on. Ariadne ships a catalog of them and you add your own; a
    /// shipped workflow is reset rather than deleted, one of yours is
    /// deleted rather than reset, and `check` reads a draft back without
    /// saving it anywhere.
    #[command(after_help = WORKFLOW_EXAMPLES)]
    Workflow {
        #[command(subcommand)]
        command: WorkflowCommand,
    },
    /// Manage OpenAI-compatible AI gateways
    ///
    /// The daemon stores each gateway with its key and pushes it to every host.
    #[command(after_help = AI_GATEWAY_EXAMPLES)]
    AiGateway {
        #[command(subcommand)]
        command: AiGatewayCommand,
    },
    /// Manage editable Perses dashboards
    #[command(about = "Manage editable Perses dashboards", long_about = "Manage editable Perses dashboards that the daemon stores and serves.", after_help = DASHBOARD_EXAMPLES)]
    Dashboard {
        #[command(subcommand)]
        command: DashboardCommand,
    },
    /// Track pull requests
    ///
    /// Follow the open requests of your repositories: yours, the ones that ask
    /// for your review, and the ones added by hand.
    #[command(
        after_help = "Examples:\n  ariadne pr ls --watch\n  ariadne pr ls --mine\n  ariadne pr ls --review-requests\n  ariadne pr add https://github.com/owner/repo/pull/42\n  ariadne pr refresh"
    )]
    Pr {
        #[command(subcommand)]
        command: crate::commands::pr::PrCommand,
    },
    /// Manage repositories
    ///
    /// The checkouts goals may work in. A repository is registered once —
    /// with the base branch its tasks branch off — and named by every goal
    /// after that; the same checkout can be registered once per base branch.
    /// Its default workflow applies when a goal leaves `--workflow` out.
    #[command(after_help = REPO_EXAMPLES)]
    Repo {
        #[command(subcommand)]
        command: RepoCommand,
    },
    /// Show and switch the webhook tunnel of the forge integrations
    /// (webhooks-and-tunnel)
    Forge {
        #[command(subcommand)]
        command: crate::commands::forge::ForgeCommand,
    },
    /// List open issues from an enabled repository forge
    Issue {
        #[command(subcommand)]
        command: IssueCommand,
    },
    /// Manage the AI permission model behind the `ai` permission mode
    /// (the-ai-permission-mode)
    ///
    /// The model answers an ACP agent's permission requests on its own, for every
    /// repository set to `ai`. It is a decision model of an AI gateway (`ariadne
    /// ai-gateway`): choose both with `permissions ai set`, then turn it on.
    /// `permissions ai show` says whether it can answer.
    #[command(arg_required_else_help = true, after_help = PERMISSIONS_EXAMPLES)]
    Permissions {
        #[command(subcommand)]
        command: PermissionsCommand,
    },
    /// Manage goals
    ///
    /// A goal is a whole effort. An orchestrator agent breaks it into tasks
    /// from the goal's own description and starts them; `goal inspect` shows
    /// what it made of it.
    #[command(after_help = GOAL_EXAMPLES)]
    Goal {
        #[command(subcommand)]
        command: GoalCommand,
    },
    /// Manage tasks
    ///
    /// A task is one unit of a goal, worked through the columns of the
    /// goal's workflow by one agent per column, all of them in one worktree
    /// of its own from its first commit to the end. Its diff and its
    /// history are here.
    #[command(after_help = TASK_EXAMPLES)]
    Task {
        #[command(subcommand)]
        command: TaskCommand,
    },
    /// Manage agent sessions
    ///
    /// A session is one agent process the daemon drives: the agent an
    /// orchestrator or a column's agent is actually working in. They are
    /// listed docker-style — live ones by default, finished ones behind --all
    /// — and one that has ended can be revived with the same conversation.
    #[command(after_help = SESSION_EXAMPLES)]
    Session {
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Show what the daemon has been doing, one line per event
    ///
    /// The agent events already recorded, and with -f the live stream on top
    /// of them: goals, tasks, sessions and pull requests as they change.
    /// Each line is `time · kind · subject · detail`; `--format json` writes
    /// one object per line, so a pipe can read it as it goes.
    Events {
        /// Keep printing events as they happen
        #[arg(short, long)]
        follow: bool,
        /// Only events of this goal
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::goal_ids))]
        goal: Option<String>,
        /// Only events of this task
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        task: Option<String>,
        /// Only events of this task and of each subtask below it
        #[arg(long, conflicts_with = "task", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        tree: Option<String>,
        /// Only events of this agent session
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::session_ids))]
        session: Option<String>,
        /// Only events of this kind (repeatable): task_updated, stop, ...
        #[arg(long = "kind", value_name = "KIND")]
        kinds: Vec<String>,
    },
    /// Show the shared list of what needs a human
    ///
    /// The same shared list as Desktop: pending questions, permissions and
    /// recovery blockers. Partial reads show only the items the daemon supplied
    /// and keep their incomplete-read warning.
    Attention {
        #[command(subcommand)]
        command: Option<AttentionCommand>,
        /// Redraw the list whenever something on it changes, until Ctrl-C
        #[arg(long)]
        watch: bool,
    },
    /// Attach to the console of a session, task or goal id
    ///
    /// The console of whichever agent that id names. A session that has ended
    /// is revived first. Leave the console with Ctrl-C twice or Ctrl-D; the
    /// agent keeps working.
    #[command(after_help = ATTACH_EXAMPLES)]
    Attach {
        /// Session, task or goal id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::attach_ids))]
        id: String,
        /// Which seat of that id to attach to (default: agent for a task,
        /// which is the agent of its current column; orchestrator for a
        /// goal; not valid with a session id)
        #[arg(long, value_parser = values::Spelling::<ariadne_core::Seat>::new())]
        seat: Option<ariadne_core::Seat>,
    },
    /// Serve Ariadne MCP tools over stdio (spawned by coding agents)
    #[command(hide = true)]
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
}

#[derive(Subcommand)]
pub(crate) enum AttentionCommand {
    /// Dismiss one occurrence without resolving its underlying request
    Dismiss { item_id: String },
}

#[derive(Subcommand)]
pub(crate) enum McpCommand {
    /// Run the stdio MCP server
    Serve,
}

#[derive(Subcommand)]
pub(crate) enum DaemonCommand {
    /// Worker update transport: read or change the explicit maintenance hold
    #[command(hide = true)]
    Maintenance {
        #[arg(long, action = clap::ArgAction::Set)]
        active: Option<bool>,
    },
    /// Start ariadned in the background
    Start,
    /// Stop a running ariadned and wait for it to be gone
    Stop {
        /// Seconds to wait for the daemon's socket to disappear
        #[arg(long, default_value_t = STOP_TIMEOUT)]
        timeout: u64,
    },
    /// Stop a running ariadned and start it again
    Restart {
        /// Seconds to wait for the daemon's socket to disappear
        #[arg(long, default_value_t = STOP_TIMEOUT)]
        timeout: u64,
    },
    /// Show daemon status, and which service manages it
    Status,
    /// Show (or follow) the daemon log
    ///
    /// Read from the daemon itself, which is where its log is whether or not
    /// anything wrote it to a file; the file under the ariadne home is the
    /// fallback for a daemon that is not answering.
    Logs {
        /// Keep printing lines as the daemon writes them
        #[arg(short, long)]
        follow: bool,
        /// Only lines from this service (`ariadned`, `ariadne-desktop`,
        /// `ariadne-cli`)
        #[arg(long)]
        service: Option<String>,
        /// Only lines at or above this level (trace, debug, info, warn, error)
        #[arg(long)]
        level: Option<String>,
    },
}

/// How long `daemon stop` and `daemon restart` wait for the daemon to be
/// gone before giving up on it, in seconds.
pub(crate) const STOP_TIMEOUT: u64 = 10;

/// Subcommand paths where `--format` has nothing to format: they hand the
/// terminal to another program, print a shell script, or answer a machine on
/// stdout in a protocol of their own. The flag is global (so `ariadne
/// --format json task ls` keeps working), which would otherwise advertise it
/// on every one of them — the hidden internal commands included.
///
/// Hiding it on a command hides it on everything under that command.
const NO_FORMAT: &[&[&str]] = &[
    &["attention", "dismiss"],
    &["completions"],
    &["attach"],
    &["mcp"],
    &["daemon", "logs"],
    &["goal", "attach"],
    &["task", "attach"],
];

/// Subcommands that render a table, and so are the ones the table flags —
/// `--no-trunc`, `-o` and `--columns` — mean anything to. They are
/// global so `ariadne -o wide task ls` works; that is also what would
/// otherwise advertise `--columns` on `task cancel`.
const LISTINGS: &[&str] = &[
    "host ls",
    "pr ls",
    "pr search",
    "agent ls",
    "agent refresh",
    "ai-gateway coding add",
    "ai-gateway coding ls",
    "ai-gateway coding rm",
    "ai-gateway ls",
    "ai-gateway models",
    "attention",
    "goal ls",
    "models ls",
    "skill ls",
    "repo ls",
    "session ls",
    "query",
    "task history",
    "task ls",
    "workflow ls",
];

/// Commands where `-q` prints only each affected row's subject.
const QUIET_OUTPUT: &[&str] = &[
    "agent ls",
    "agent refresh",
    "agent update",
    "ai-gateway coding add",
    "ai-gateway coding ls",
    "ai-gateway coding rm",
    "ai-gateway ls",
    "ai-gateway models",
    "attention",
    "goal cancel",
    "goal complete",
    "goal create",
    "goal ls",
    "goal rm",
    "models disable",
    "models enable",
    "models ls",
    "pr review",
    "query",
    "repo add",
    "repo ls",
    "repo rm",
    "repo update",
    "session kill",
    "session ls",
    "session resume",
    "session send",
    "skill create",
    "skill ls",
    "skill reset",
    "skill rm",
    "skill set",
    "task approve",
    "task cancel",
    "task create",
    "task history",
    "task ls",
    "task move",
    "task retry",
    "task rm",
    "task send-back",
    "task update",
    "workflow create",
    "workflow ls",
    "workflow reset",
    "workflow rm",
    "workflow update",
];

/// Subcommands that print something long enough to page.
const PAGED: &[&str] = &["session logs", "task diff", "task logs", "workflow show"];

/// Subcommands whose table is a picture of live state and so take `--watch`:
/// each declares the flag itself rather than through a global, since (unlike
/// the listing flags) it means something to redraw for and nothing to parse
/// with on every other command. Test-only: nothing at runtime hides the flag
/// on the caller's behalf, so nothing at runtime needs the list.
#[cfg(test)]
const WATCHED: &[&str] = &["attention", "goal ls", "session ls", "task ls", "pr ls"];

/// The clap command, with each global flag hidden wherever it does nothing.
///
/// The colour of clap's own help and usage errors is settled here too, from
/// the `--color` on the command line it is about to parse: by the time we
/// hold a parsed `Cli`, the help it refused the line with has been printed.
pub(crate) fn command() -> clap::Command {
    let cmd = Cli::command().color(ColorChoice::from_argv(std::env::args()).for_clap());
    let cmd = NO_FORMAT.iter().fold(cmd, |cmd, path| {
        hide(hide(cmd, path, format_arg()), path, color_arg())
    });
    // `--color` and `--endpoint` are a host's own here, not the global
    // settings: keep the global ones off these two commands without a flag.
    let cmd = [["host", "add"], ["host", "edit"]]
        .iter()
        .fold(cmd, |cmd, path| {
            hide(
                hide(cmd, path, no_flag_color_arg()),
                path,
                clap::Arg::new("endpoint").hide(true),
            )
        });
    let cmd = listing_args()
        .into_iter()
        .fold(cmd, |cmd, arg| hide_unless(cmd, "", LISTINGS, arg));
    let cmd = hide_unless(cmd, "", QUIET_OUTPUT, quiet_arg());
    hide_unless(cmd, "", PAGED, pager_arg())
}

/// Hide `arg` on the subcommand at `path` (`[]` = this command itself).
///
/// A global argument is not there to mutate: clap only copies it into the
/// subcommands as it builds them, and skips the copy where the subcommand
/// declares that name itself. So this declares it — same flag, same values,
/// out of the help. Hiding it on a command hides it on everything under that
/// command.
fn hide(cmd: clap::Command, path: &[&str], arg: clap::Arg) -> clap::Command {
    match path {
        [] => cmd.arg(arg),
        [name, rest @ ..] => cmd.mut_subcommand(name, |sub| hide(sub, rest, arg)),
    }
}

/// Hide `arg` on every runnable command except the ones `shown` names.
///
/// The same shadowing as [`hide`], applied the other way round: the flags
/// that only a listing (or only a pager) honours are worth naming by where
/// they belong rather than by the twenty places they do not.
fn hide_unless(cmd: clap::Command, path: &str, shown: &[&str], arg: clap::Arg) -> clap::Command {
    let subcommands: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .collect();
    // A command with subcommands is a grouping and honours nothing itself —
    // unless it takes an argument of its own too, as `completions <SHELL>`
    // does next to `completions install`. That one is run as itself, so the
    // flags it does not honour have to be hidden on it as well as below it.
    // `attention` also runs without its optional `dismiss` subcommand.
    let runs_itself =
        subcommands.is_empty() || cmd.get_positionals().next().is_some() || path == "attention";
    let cmd = match runs_itself && !shown.contains(&path) {
        true => cmd.arg(arg.clone()),
        false => cmd,
    };
    subcommands.into_iter().fold(cmd, |cmd, name| {
        let arg = arg.clone();
        cmd.mut_subcommand(name.clone(), |sub| {
            let below = match path {
                "" => name.clone(),
                _ => format!("{path} {name}"),
            };
            hide_unless(sub, &below, shown, arg)
        })
    })
}

/// The shadow copies: every flag as its derive declares it, minus the help.
fn format_arg() -> clap::Arg {
    clap::Arg::new("format")
        .long("format")
        .hide(true)
        .value_parser(clap::value_parser!(Format))
        .default_value("table")
}

fn color_arg() -> clap::Arg {
    clap::Arg::new("color")
        .long("color")
        .hide(true)
        .value_parser(clap::value_parser!(ColorChoice))
        .default_value("auto")
}

/// The global colour setting with no flag to set it, on a command whose own
/// `--color` means something else.
fn no_flag_color_arg() -> clap::Arg {
    clap::Arg::new("color")
        .hide(true)
        .value_parser(clap::value_parser!(ColorChoice))
        .default_value("auto")
}

fn pager_arg() -> clap::Arg {
    clap::Arg::new("no_pager")
        .long("no-pager")
        .hide(true)
        .action(clap::ArgAction::SetTrue)
}

fn listing_args() -> Vec<clap::Arg> {
    vec![
        clap::Arg::new("no_trunc")
            .long("no-trunc")
            .hide(true)
            .action(clap::ArgAction::SetTrue),
        clap::Arg::new("layout")
            .long("output")
            .short('o')
            .hide(true)
            .value_parser(clap::value_parser!(Layout))
            .default_value("normal"),
        clap::Arg::new("columns")
            .long("columns")
            .hide(true)
            .value_delimiter(',')
            .action(clap::ArgAction::Append),
    ]
}

fn quiet_arg() -> clap::Arg {
    clap::Arg::new("quiet")
        .long("quiet")
        .short('q')
        .hide(true)
        .action(clap::ArgAction::SetTrue)
}

#[cfg(test)]
mod tests;

#[derive(Subcommand)]
pub(crate) enum HostCommand {
    /// Resume the saved setup and recheck worker prerequisites
    Resume { name: String },
    /// Inspect a worker without changing it
    Inspect {
        name: String,
        #[arg(long)]
        ssh: String,
    },
    /// Review setup actions and prerequisites without changing the worker
    Review {
        name: String,
        #[arg(long)]
        request: std::path::PathBuf,
    },
    /// Start or safely retry SSH worker setup from a JSON request file
    Setup {
        name: String,
        /// JSON file with SSH access and a local or release binary source
        ///
        /// For a local source, `cli` and `daemon` are paths on the machine that runs the settings daemon.
        #[arg(long)]
        request: std::path::PathBuf,
    },
    /// Update an SSH worker after running tasks finish
    Update {
        name: String,
        #[arg(long)]
        request: std::path::PathBuf,
    },
    /// Show worker update progress and per-step failures
    UpdateStatus { name: String },
    /// Show durable SSH worker setup progress and per-step failures
    SetupStatus { name: String },
    /// List each saved worker setup and update, with its state
    Setups,
    /// Delete the saved record of a setup that stopped; the worker keeps its files
    Discard { name: String },
    /// List host names, addresses and status
    Ls,
    /// Add a host to the local daemon and show its row
    Add {
        /// The host name: letters, digits, `-` and `_`
        #[arg(value_parser = host_name)]
        name: String,
        /// The address of the daemon: a socket path, an `http://` URL, or an SSH target
        #[arg(long = "endpoint", id = "host_endpoint")]
        endpoint: String,
        /// The far daemon's address, for an SSH host
        #[arg(long)]
        remote: Option<String>,
        /// The colour of the host
        #[arg(long = "color", id = "host_color", value_parser = host_color())]
        color: Option<String>,
        /// The Lucide icon name of the host
        #[arg(long, value_name = "NAME", conflicts_with = "no_icon")]
        icon: Option<String>,
        /// Add the host with its default icon
        #[arg(long)]
        no_icon: bool,
    },
    /// Change a host and show its row
    ///
    /// Only the flags you give change. Give at least one.
    Edit {
        /// The host to change
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::editable_hosts))]
        name: String,
        /// The new address of the daemon
        #[arg(long = "endpoint", id = "host_endpoint")]
        endpoint: Option<String>,
        /// The new far daemon address
        #[arg(long, conflicts_with = "no_remote")]
        remote: Option<String>,
        /// Clear the far daemon address
        #[arg(long)]
        no_remote: bool,
        /// The new colour of the host
        #[arg(long = "color", id = "host_color", value_parser = host_color(), conflicts_with = "no_color")]
        color: Option<String>,
        /// Clear the colour of the host
        #[arg(long)]
        no_color: bool,
        /// The new Lucide icon name of the host
        #[arg(long, value_name = "NAME", conflicts_with = "no_icon")]
        icon: Option<String>,
        /// Clear the icon of the host
        #[arg(long)]
        no_icon: bool,
    },
    /// Remove a host from the local daemon
    Rm {
        /// The host to remove
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::removable_hosts))]
        name: String,
    },
    /// Reconnect one named host, or each named host, and show the result
    ///
    /// Waits until each host is `ready` or `down`, then prints its row.
    /// Exits 1 when a host is not `ready` at the end.
    Reconnect {
        /// A host name, or `all` for each named host
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::reconnect_hosts))]
        name: String,
        /// Seconds to wait for each host to be ready or down
        #[arg(long, default_value_t = 30)]
        timeout: u64,
    },
}

/// The values of `HostColor`, as the API spells them.
const HOST_COLORS: [&str; 8] = [
    "red", "orange", "amber", "green", "teal", "blue", "violet", "pink",
];

fn host_color() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(HOST_COLORS)
}

/// A host name has only letters, digits, `-` and `_` (hosts, "Characters of a
/// host name"), so a path, a URL or a `host:port` is an address that
/// `--endpoint` takes.
fn host_name(value: &str) -> Result<String, String> {
    if value.starts_with('~') || value.contains(['/', ':', '.', '@']) {
        Err(format!(
            "{value} looks like an address: use --endpoint for a daemon address"
        ))
    } else {
        Ok(value.into())
    }
}

#[derive(Subcommand)]
pub(crate) enum UpdateCommand {
    /// Compare the installed version with the latest stable release
    Check,
    /// Install the latest stable release after verification
    Install {
        /// Require the tag returned by a previous check
        #[arg(long)]
        tag: Option<String>,
    },
}
