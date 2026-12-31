---
id: command-line-interface
status: current
updated: 2026-12-31
areas: [cli]
commits: [3dcba5f1, e94647fd, 3cd70453, 9f7fa36b, 1a862dfe, 87fa62cf, 03f9c8b7, 29e6d84e, 1b09ac10, 2a65c9cb]
tests:
  - crates/ariadne-cli/src/commands/workflow.rs
  - crates/ariadne-cli/src/cli/tests.rs
  - crates/ariadne-cli/tests/ai_gateways.rs
  - crates/ariadne-cli/tests/cost.rs
  - crates/ariadne-console/src/usage.rs
  - crates/ariadne-cli/src/output.rs
  - crates/ariadne-cli/src/commands/models.rs
  - crates/ariadne-cli/src/commands/permissions.rs
  - crates/ariadne-client/src/lib.rs
  - crates/ariadne-cli/src/commands/resolve.rs
  - crates/ariadne-cli/src/commands/session.rs
  - crates/ariadne-cli/src/commands/task.rs
  - crates/ariadne-cli/tests/task_hosts.rs
  - crates/ariadne-cli/tests/task_create.rs
  - crates/ariadne-cli/src/error.rs
  - crates/ariadne-cli/src/telemetry.rs
  - crates/ariadne-cli/src/complete.rs
  - crates/ariadne-daemon/tests/it/doctor.rs
  - crates/ariadne-cli/src/commands/doctor.rs
  - crates/ariadne-cli/src/commands/doctor/checks.rs
  - crates/ariadne-cli/src/commands/doctor/agents.rs
  - crates/ariadne-cli/src/commands/events.rs
  - crates/ariadne-cli/src/commands/console/terminal.rs
  - crates/ariadne-cli/src/output/table.rs
  - crates/ariadne-cli/src/output/listing.rs
  - crates/ariadne-cli/src/commands/attention.rs
  - crates/ariadne-cli/tests/attention.rs
  - crates/ariadne-cli/src/commands/agent.rs
  - crates/ariadne-cli/src/commands/skill.rs
  - crates/ariadne-cli/src/commands/console.rs
  - crates/ariadne-cli/src/commands/transcript.rs
  - crates/ariadne-console/src/trajectory/view.rs
  - crates/ariadne-console/src/trajectory/print.rs
  - crates/ariadne-cli/src/commands/query.rs
  - crates/ariadne-cli/src/commands/task/edit.rs
  - crates/ariadne-cli/src/commands/goal.rs
  - crates/ariadne-cli/src/commands/repo.rs
  - crates/ariadne-cli/src/commands/attach.rs
  - crates/ariadne-cli/tests/attach.rs
  - crates/ariadne-cli/src/commands/pr.rs
---

# Command-line interface

`ariadne`: the surface a person drives the daemon from. One verb per action, a
help screen that explains itself, and a failure that fits on one line.

## Scope

In: the command tree and its shape, display and listing flags, status
filters, model and effort flags, what a failure prints and exits with, shell
completions, and `ariadne doctor`.

Out: the daemon endpoints behind the commands (012), and the MCP server the
same binary also serves (013).

## Behavior

1. Every user-facing action exists both here and in the desktop app.
2. The tree is one verb per action, grouped by entity — `version`, `doctor`,
   `completions`, `daemon`, `agent`, `models`, `query`, `skill`, `workflow`
   (030), `pr` (026), `repo`, `forge` (027), `issue` (028), `permissions`,
   `goal`, `task`, `session`, `events`, `attention`, `attach`, plus the one
   hidden command the agents use (`mcp serve`). Nothing in the tree launches
   an agent or reports on one's behalf: the daemon's ACP runtime does both
   (021).
2a. `ariadne daemon start` launches `ariadned` where it is not already
    answering; `ariadne daemon stop` waits for its socket to go; `ariadne
    daemon restart` runs the service manager's own restart where one manages
    this home, and a stop followed by a start where none does; `ariadne
    daemon status` reads its health and, on this machine, the pid and the
    service that manages it; `ariadne daemon logs [-f]` reads its ring
    buffer over the API, falling back to the log file when the daemon does
    not answer.
    Explicit worker update and maintenance commands follow spec 037, rules 70–74.
2b. `ariadne forge tunnel [on|off]` shows the webhook tunnel or switches it;
    the tunnel itself, what it carries and what stays registered without it,
    are 027's own.
3. The root and every group share one help-screen shape, and no help screen
   leaks the endpoint of the shell it runs in.
4. Display flags (`--format`, and the listing flags) parse on either side of
   the subcommand, and are advertised exactly where they are honoured — never
   on a command that would ignore them.
5. A listing hides finished work behind the same flag everywhere (`--all`).
6. A status filter takes only the values the daemon knows, spelled in kebab or
   in snake case, several on one flag; a value that is no spelling of one
   lists the real ones.
7. A model is chosen for every agent on the line, with an effort beside it,
   and it is required: `goal create --model` and the `=MODEL` half of every
   `--agent` slot must be written, a bare agent names no model, and
   `--model default` is refused — only `--effort` still takes that word. A
   missing model, a model naming no agent, an effort with no meaning and an
   agent slot missing a half are usage errors, refused before anything is
   sent. Which agents exist is the daemon's registry: an agent id is sent as
   typed, and the daemon refuses one it does not hold (011).
7a. `ariadne models ls` lists what every agent can be pinned to, narrowed to
    one agent on request; `ariadne models show` shows one model and the
    efforts it takes; `ariadne models enable` and `ariadne models disable`
    let agents be staffed on a model again or stop them; `ariadne models
    rank` sets or clears the user's rank of a model, the staffing ladder's
    own (011).
8. The empty list is a flag of its own wherever a repeatable flag names one,
   since a repeatable flag cannot be given zero times on purpose:
   `--clear-depends-on` for a task with nothing to wait for.
9. Every judgement about a goal's work can be made from here too: the
   workflow its tasks run through (`goal create --workflow`, fixed once the
   goal is created, and the first repository's default where it is not
   given: 030), how each task is staffed (`--agent`, rule 38), and whether
   the goal is over (`goal complete`) or cancelled outright, with every task
   under it (`goal cancel`), behind the usual confirmation.
10. Removed: `task messages` is gone with the agent messages (018).
11. `task history` is a table too: each row is one transition, `from` and
    `to` painted with the same status glyphs every other status cell carries.
12. `ariadne events` prints one line per event, `time · kind · subject ·
    detail`. An agent event's detail is the daemon's non-empty `summary`; a
    recorded tool call with no summary names its tool and first argument, and
    a recorded tool result reads its tool and argument from its matching
    opener instead of its tool-use id. The
    snapshot it opens with is the 200 most recent recorded events, asked for
    newest first and printed oldest first, so `-f` goes on in the same
    direction. `--goal` narrows that snapshot at the daemon (012), like
    `--task` and `--session`.

13. A failure prints `error: <sentence>` and nothing else: no `Caused by:`
   block, no transport detail, no repeated envelope. Attach failures keep
   recovery commands in the rendered hint on that same line. `--format json`
   prints the daemon's envelope instead, so a script keeps the status and code
   the human line drops.
13a. A route whose contract carries no body on success — a `204`, or a `200`
   answered empty — is read as success without decoding anything:
   `Client::send_no_content` reads the status alone and never asks the body
   to parse. A route that does return JSON still reports a malformed or
   missing body as a decode error, since that path is never touched by the
   bodyless one. A failed call keeps the daemon's own error envelope either
   way, decided from the status before either path looks at the body.
14. The exit code says what kind of failure it was, and every kind has one of
   its own; it is documented in `ariadne --help`.
15. Completions are generated for bash and zsh and complete against live data:
    candidates newest first, live sessions before ended ones when attaching,
    the efforts an entry lists and no others. `completions install <shell>`
    writes the registration into that shell's own startup file.
16. `ariadne doctor` answers why the daemon will not start — including a
    database written by a release whose migrations this one no longer ships,
    which it names along with the file to delete (016).
17. A tool is checked for its version as well as its presence where a version
    is what decides: git below 2.42 has no `worktree add --orphan` and so
    cannot start a task in a repository with no commits (002), which is a
    warning naming that one case, on this PATH and on the daemon's alike.
18. `skill ls` marks an orchestrator-only skill while leaving it available to
    inspect, edit and reset; `skill inspect` shows one skill's summary, scope
    and source beside its whole document, and `skill get` prints that
    document alone, raw, ready to pipe to a file a `skill set --file` can
    read back.
19. `doctor` reports every installed and configured agent from the daemon's
    cached probe, and each agent that is pinned and not installed (043, rule
    49).
    It shows measured capabilities, every degraded feature, and the rejection
    reason when the agent cannot satisfy the required contract. One ready
    agent is enough; a registry with none is a failure, since no session can
    be spawned, and the failure names `ariadne agent ls --available` and
    `ariadne agent install <id>`. Beside the agents it checks `git` and `gh`, on this
    PATH and on the daemon's.
20. Each `doctor` section is a shared output table: its check, verdict and
    detail columns fit the terminal, and `--no-trunc` prints their cells whole.
21. `task ls`, `goal ls`, `session ls` and `attention` take `--watch`: the
    table is redrawn whole on every event the command cares about, coalesced
    over a short settle window so one change is one redraw, until Ctrl-C.
    Every filter the command takes still narrows what a redraw shows, the
    redraw escapes only reach a real terminal, and `--watch` is advertised
    only on these four commands. `goal ls` redraws after task creation and
    task updates, because its task progress column changes with them.
22. A screen of several tables is fitted once, across every group of rows.
    A `--columns` naming an unknown column fails before the screen prints.
    `ariadne attention --columns` displays the daemon's shared items in the
    selected column order. Its columns are `id` (item ID), `title` (summary),
    `reason` (cause), `task` (affected task labels, or `-`), and `age` (time
    since the occurrence). The default output retains its detailed section.
    Item membership follows 031, without local goal, task or session fallback rows.
23. A heading is one style everywhere: a section heading and the column header
    of a table are both bold and uppercase. `-q` prints the first cell of
    every row of every group, and nothing else — and, like every other `-q`
    listing, it reads no `--columns` and so refuses none.
24. Human mutation output is one styled line. Quiet mutation output is only
    the affected id. Inspect keys use lowercase space-separated words.
    `ariadne goal inspect` shows its workflow and its columns (rule 40), and
    no landing and no goal branch. `pr inspect` prints a fixed reading order
    of its own, the body last after a `---` line (rule 42).
    Missing session goals, tasks and seats print a dash. An agent seat whose
    task agent still has a workflow column names it too, `agent · develop`;
    every other seat names only itself.
    A row's subject column is `title`, except that the agent listing keeps `agent`.
    Boolean columns use the shared `yes_no` wording. Every empty listing states
    what is empty, then gives the next command when one exists.
25. `ariadne agent ls|update` lists and edits the flags each installed or
    configured agent is launched with, keyed by its registry id. `ls` also
    shows the installed version and the version of an upgrade, and `ls
    --available` lists the agents that are not installed. `ariadne agent
    install|upgrade|uninstall` changes what is installed (043, rules 46 and
    47). `update` takes a flag list, a
    clear, or a reset, and only one of them, and a flag value that reads like
    a flag of the CLI's own is taken as it is. `ariadne agent refresh` reprobes
    every installed and configured agent, then lists the daemon's result with each id,
    status and command, plus the reason of every rejected agent. Its JSON is
    the daemon's list without the agents that are not installed.
26. `ariadne session ls` lists one filtered page of Ariadne sessions and
    PR review sessions. Its columns are `id`, `title`, `status`, `goal`,
    `task`, `seat`, `agent`, `model`, `age` and `tokens`; `directory` is
    available with `--columns`. The `seat` column names a column agent's
    workflow column beside its seat, `agent · develop`; every other seat
    names only itself (rule 24). That column reads the task behind each row.
    Its filters and paging follow 012. A date activity bound uses the start of
    its UTC day for `--since` and the end for `--until`. The table ends with
    `<shown> of <total> sessions` and a reusable next-page command when the
    daemon returns a cursor. `--all` follows every cursor into one table and
    cannot be combined with `--cursor`. JSON preserves the page object, while
    quiet output prints its session ids. `session discover` does not exist.
27. `ariadne attach`, `goal attach` and `task attach` open the console of the
    session an id names, revived first when it is gone. A whole ID goes
    to the daemon with no list read. For a session, `far~TASK~SESSION` (037,
    rule 105) is also a whole ID. A finished
    task whose worktree is gone revives its session. On a terminal it is the
    full-screen console (008, rules 39 to 58), with no flag. With stdin or stdout redirected it is the plain line
    protocol over the trajectory stream (040, rule 45): one `kind · summary`
    line for each finished item, the numbered options of a permission that
    waits, and one prompt for each line read. A number answers that
    permission. `session send` posts one line to that same console input.
    A session that attach itself revived ends with its console: when the
    console closes — whether by leaving the console or by SIGHUP or SIGTERM
    on Unix (console close on Windows) — attach reads the state of the
    session and kills it (`POST /v1/sessions/{id}/kill`) when no turn runs
    and no message waits behind one. With a turn running or a message
    waiting it leaves the session alone, and says how to kill it. Attach
    does not check whether another console is open on that session, so the
    reviving console ends it between turns even if a second console later
    attached. A session that was live before the attach, and one revived by
    `session resume`, is never ended this way.
    `session logs` and `task logs` print the typed turns of the trajectory
    routes (040, rules 41 to 44), with local times:
    - Each turn is its prompt, one activity line and its answer. Under the
      prompt are the steps of its `attention`, and a line with the count
      `attention_more` when that is above zero.
    - `--steps` prints each step of the turn under it, read from the steps
      route, in place of the attention.
    - `--kind` keeps the steps of the step kinds it names. `--tail N` keeps
      the last N turns, and reads older pages until it has them. `--since`
      keeps the turns that started, ended or still run at or after its
      instant, and the steps at or after it.
    - `--kind` and `--since` narrow the attention a folded turn shows, as
      they narrow its steps.
    - `--format json` prints one typed turn in each line. With `--steps` the
      turn carries all its steps; without, `earlier_steps` counts them.
    - `-f` follows the trajectory stream, with snapshots of 50 turns. At the
      start it reads older pages as far as `--tail` and `--since` reach. It
      prints each finished item one time: a prompt when its turn opens, a
      step when it is settled, and the activity line and answer when the
      turn closes. With `--format json` it prints the typed turn when it
      closes, in one line, with all its steps under `--steps`.
    - A dropped stream, a `resync` and a skipped revision reconnect. The
      follow reads older pages until it reaches a turn it has seen, so a
      turn that opened and closed while the stream was down prints too.
      It also reads the stored steps of each turn with a permission or a
      question that it printed while it waited, so a close that came while
      the stream was down prints too. Only what was not printed prints.
    - The daemon sends the steps of a revision before the header of a turn
      they open, as the note of `session_start` before its turn. The view
      and the follower keep such a step until its turn comes, and it prints
      under that turn, open or closed, in text, JSON and the piped console.
    - A close that comes on the live stream after its turn closed prints
      too, from the step the update sends. A close after its turn closed
      prints whole, under a line that names its turn by time and prompt.
      A diagnosis that comes after its error prints once, as a
      `diagnosis:` line under it.
      A follow ends when the session is
      no longer live and no turn runs.
    - A piped console answers with a number only the permission that waits
      when the line is read, and only once. Any other line is a prompt.
30. `session inspect` shows a reported context window as `<used> / <size>`
    with the compact token spelling. It shows no context line when the agent
    has not reported one.
30a. `session inspect` prints `continues`, the session replaced by a switch, or a dash.
31a. `session switch` <id> --model AGENT:MODEL [--effort EFFORT]` switches
    the session to a new conversation on the requested pin, preserving its
    seat. It refuses `--model default` locally; `--effort default` leaves
    effort unpinned. It prints the new session id and pin, or the full DTO
    with `--format json`; daemon refusals print whole.
31b. `session resume <id>` revives an ended session on a fresh agent
    process, the same conversation, and says whether a relaunch was needed;
    `session kill <id>` kills its agent process and retires the row, behind
    the usual confirmation.
32. `ariadne permissions ai` manages the AI permission model behind the `ai`
    permission mode (022); `ariadne permissions` prints the group help and
    accepts no flat command. `show` is a key-value block of the whole status:
    the gateway and the model in use, their `source` (`own` or `default`), the
    thresholds, the state and the reason of an `unavailable` one. `--format json` prints the DTO unchanged. `enable` and
    `disable` turn the model on and off. `set` changes `--gateway`, `--model`,
    `--allow-threshold` or `--deny-threshold`; `--use-default` clears the own
    gateway and model, and takes neither of the two. At least one flag is
    required, and only the flags given reach the daemon. Each of the three ends at once on
    the state that the daemon answers. A bad threshold is refused locally, in
    the words the daemon would use, before anything is sent. The daemon's
    refusal of a model that cannot answer survives whole. An `ai_disabled`
    refusal — here and on `repo add|update --permission-mode ai` alike —
    carries the hint `run ariadne permissions ai enable`.
    `enable`, `disable` and `set` are written on `local`, which syncs them to
    every host (037, rule 28).
    `permissions ai show --host all` prints one block per ready host, in
    registry order, headed by its name, with a warning for each host that
    fails, as every read that each host answers does (rule 46b).
33. `ariadne permissions ai test --tool <title> [--kind <K>] --input <json>
    [--option <name>]... [--location <path>]... [--workspace <dir>]` sends one
    request to the AI permission model without selecting or recording an
    approval. `--tool` is the tool call title the model sees, not the tool
    name. It refuses invalid input JSON locally,
    prints one score line for people and the response unchanged with
    `--format json`.
34. `ariadne doctor` reports the AI permission model next to the daemon's own
    environment (rule 19), and it never fails the report, since `ai` is one
    permission mode among four: `ai permissions` is `ok` for `disabled` and
    `ready`, and a warning with the reason for `unavailable`. It judges the
    model in use (022, rule 4), and says when that is the default.
34b. Every command exports one command count and duration to the daemon's OTLP
    endpoints. The count has its command path and outcome. Warnings and
    errors export as OTLP logs. `ARIADNE_TELEMETRY=off` disables this pipeline.
    Prompt and message values never enter telemetry. Exit flushes both signals
    within 250 ms. `mcp serve` and `attach` export every 30 seconds. `daemon
    start` exports nothing until its daemon answers.
34a. `ariadne permissions learned` lists, shows, removes and widens or narrows
    learned permissions. `list` shows the columns id, repository, tool, level,
    family, key, scope, target, selected, ai, created and updated; it has no
    source column. The AI column shows the label and danger to four decimal
    places, or a dash where the model did not score the row. `show` prints
    every field: the level, the family, the key, the risk tags and the scope
    among them, and the JSON fields pretty-printed, the raw input in the
    tool call included. `scope <id> <all|repository>` sends the chosen scope
    to `PUT /v1/permissions/learned/{id}` (012, rule 26) and prints the
    updated row; a scope that is neither word is refused locally, before
    anything is sent, and the daemon's own refusal of an unknown id or a bad
    scope prints whole. There is no `add` or `edit`. A repository can be an
    id or path, and every verb supports JSON.
35. `ariadne query EXPR [--at RFC3339|SPAN | --since RFC3339|SPAN [--step
    SPAN]]` evaluates a PromQL expression through the daemon's Prometheus
    API (034, rules 18 to 20). It is a listing: it takes the table flags,
    and `--format json` prints the daemon's answer whole. `ariadne stats`
    is removed.
36. `ariadne workflow` manages the workflow catalog (030) the way `ariadne
    skill` manages skills: `ls` lists every workflow, shipped and written,
    its `name` column marked `builtin` with the shared `yes_no` wording and
    its `columns` column the titles of its steps joined with ` → `; `show`
    prints the document whole, through `$PAGER` as `task diff`
    does, and `--format json` prints the DTO; `create --file <path>|-` and
    `update --file <path>|-` read the document from `--file`, or from stdin
    where none is named or where `-` names it, and send `{document}`; `reset`
    puts a shipped workflow back on the text Ariadne
    ships, and `rm` deletes one of the user's own, each behind the usual
    confirmation. `check --file <path>|-` posts the document to the parse
    route without saving it anywhere: it prints the columns of a document
    that parses, or the daemon's `workflow_invalid` refusal read apart from
    the rest — the line named in its `details` beside the sentence next to
    it, `line <N>: <message>` — as a usage error; every other daemon refusal
    of a workflow command prints whole, the way any other command's does.
37. A goal is run through a workflow with `goal create --workflow <name>`;
    `repo add --workflow <name>` and `repo update --workflow <name>` set a
    repository's own default, which `repo ls` and `repo inspect` show. Both
    complete the name against `GET /v1/workflows`. There is no `--landing`:
    a workflow's own gates decide how a task ends (030). `repo rm` deletes a
    registered repository, behind the usual confirmation.
38. A task is staffed with `--agent STEP[:SKILLS]=MODEL[@EFFORT]`,
    repeatable, one per column, sent as `agents`. `SKILLS` is optional and
    comma-separated; left out, the column stages its own. `task update
    --agent` replaces the task's whole staffing, and `task update` takes no
    `--model` or `--effort` of its own: a pin belongs to a column's agent.
    There is no `--author`, `--reviewer` or `--no-reviewer`, and no help
    text names an author, a reviewer or a landing.
39. `task ls` carries a `step` column after `status`; `--step <id>` narrows
    the list to it, client-side, the way every filter the daemon's own
    listing does not know narrows elsewhere in this tree. `task inspect`
    prints the task's `workflow`, its current `step`, and one line per
    column of the goal's workflow — the column, its skills, its pin and its
    session, a column nobody has staffed yet included. `task history`
    paints the column a move left and the one it entered beside the from and
    to statuses.
39a. `task cancel` cancels a task, behind the usual confirmation; `task retry`
    retries a failed one; `task diff` shows the task branch's diff against
    its base, or the diff of the request that a review or babysit task works
    on (012), coloured and paged on a terminal, the daemon's bytes alone in
    a pipe.
40. `goal ls` prints each goal's non-cancelled task progress after its status,
    with failed and stalled task counts. `goal inspect` prints the lane task
    summary, the goal's workflow and, one line per column, its capability
    band — every rank it lists (030) — and its gate.
41. `task attach --step <id>` opens the console of that column's agent,
    live or revived, whether or not it is the task's current column; left
    out, `task attach`, `ariadne attach` and `task logs` resolve the task's
    current column first and pick that column's agent's session, live or
    revived, however the sessions of the columns the task has left are
    listed. `--seat` takes `orchestrator`, `agent`, `reviewer` or `keeper`
    wherever a seat is, and `session ls --seat agent`
    lists every column session. A status filter takes the six statuses of
    001 and no other word.
42. `pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill
    S]... [--attach]` asks Ariadne to review a request of your own (029);
    `--model` takes the spelling every other `--model` takes and refuses
    `default`, a review pinning a model of its own. `--model` is required
    with neither `--stop` nor `--again`: there is no repository pin to fall back to, so
    leaving it out is a usage error naming `--model`. `--attach` waits for
    the review session to start and opens its console, with `ariadne attach`. `pr review <repo> <number> --stop` sends `{asked:
    false}` alone and conflicts with `--model`, `--effort`, `--skill` and
    `--attach`. It prints one styled mutation line, the request id with
    `-q`, and the DTO with `--format json`.
    `pr review <repo> <number> --again` posts an empty body to the round route (029 rule 8).
    It conflicts with `--model`, `--effort`, `--skill`, `--attach` and `--stop`.
    Proof: `commands/pr.rs::pr_review_again_conflicts_with_every_asking_flag`,
    `::pr_review_again_posts_an_empty_round_request`.
42a. `pr search --repo <repo> <query>` searches the last fetched open
    requests of that enabled repository that are not yours; `pr refresh
    [--repo <repo>]` requests a fetch for that repository's requests, or
    every enabled repository's where none is named. It returns after the
    fetch wakes, so a following `pr ls` can still show the previous list.
43. `--host local|NAME|all` selects the host a command runs on. A value with
    `/`, `:`, `.` or `@`, or that starts with `~`, looks like an address: it is
    refused, and the refusal names `--endpoint`. The CLI reads the host
    registry from `GET /v1/hosts` on the local daemon (spec 037, rule 4). The
    help of `--host` names `local`, a host name and `all`, and says that `all`
    is for reads.
44. `local` keeps the endpoint the CLI resolved. A named host is reached on
    the `endpoint` of its registry row. An unknown name is a usage error that
    names each configured host with its status, even for a local-only command.
    A host that is not `ready` is a usage error with its status and its error,
    before any local-only command guard. A local-only command refuses `all`
    before registry access, even when the local daemon is down. If registry
    access fails, a local-only command still refuses a named host with its
    usage message. Each status in a message or a warning is lowercase, as
    the registry spells it.
45. Each command path declares one kind, in `hosts.rs` `KINDS`. The kind never
    comes from the last word of the path. The kinds are: a list; a read of
    one ID; a read that every host answers (`version`, `doctor`,
    `completions`, `forge tunnel` with no argument, `workflow check`,
    `permissions ai test`, `permissions ai show`, `daemon status`,
    `models show`, `ai-gateway models`, `ai-gateway default` with no arguments,
    `skill get`, `skill inspect`, `workflow show`); a stream
    (`events`, `session logs`, `task logs`, `daemon logs`); a write; a
    host-owned write (`repo add`, `repo update`, `repo rm`); and local only. `forge tunnel on|off`,
    `models rank|enable|disable`, `dashboard set|rm|reset`,
    `agent install|upgrade|uninstall` (043, rule 48) and
    `ai-gateway add|edit|rm`, `ai-gateway coding ls|add|rm`, `ai-gateway default GATEWAY MODEL` and
    `ai-gateway default --clear` (042) are local only:
    `local` writes them and syncs them to every host (037, rule 126).
46. With `all`, the CLI reads a list from each ready host at the same time,
    and prints one list in registry order (rule 46a). A host that is not
    ready, has no endpoint or fails gets one warning on stderr, and the list
    succeeds while one host answers. A read that is not a list follows rule 46b.
    Watched goal, task, session and PR lists redraw one merged table after
    events from any ready host. Attention redraws its merged view too.
    Event and daemon log followers run concurrently across ready hosts.
    Each output line names its host; JSON events carry a `host` field.
    Task and session log followers select the host that has the ID.
    A host unavailable at startup or dropped during following gets one warning.
    A failed watch snapshot retires that host before the next redraw.
    Its later stream disconnect does not print another warning.
    Other hosts continue. Dropped hosts are not reconnected.
    Ctrl-C cancels all followers and child processes.
    These forms work with only `local` in the registry.
    A write with
    `all` is refused, and the refusal names only the
    hosts that take this write: each ready host, or `local` alone for a
    synced setting.
46a. A list with `all` has the form of the same list without `--host`, with
    one table fitted across every host. `HOST` is its first column, also
    with `--columns`, and with `local` alone. Colour, terminal fit,
    `--no-trunc` and `-q` (IDs only) are those of the list without `--host`.
    A summary line, such as `N of M sessions`, prints one time and counts
    every host. `attention` keeps its bullets, with a `host:` line on each
    item and `--host NAME` on each command it names. A list that is empty on
    every host prints its empty note one time. A host's hint and its
    incomplete-read note start with the host name, and a `Next:` command
    adds `--host NAME`. `--format json` keeps the JSON form: an array stays
    an array and an object stays an object, and each item has a `host` key.
    In an object, arrays join, counts add up, and a flag holds where it holds
    on every host. The `session ls` `next_cursor` is an object with one cursor
    for each host name. `--cursor` with `all` is a usage error that names
    `--host NAME`; `--limit` applies to each host. A host where the ID of a
    filter (`task ls --goal G`) resolves to nothing adds no rows and no
    warning. When no host resolves it, the command fails as not found.
46b. A read that is not a list, with `all`, runs on each ready host at the
    same time, in this process: the CLI never runs its own binary for it. A
    host that is not ready or fails gets one warning on stderr,
    `warning: <host>: <reason>`, with the true error of that host, and the
    other hosts still print. A read of one ID prints the answer of the one
    host that has the ID, after a first line `host: <host>`; in JSON the
    answer has a `host` field. A host that lacks the ID gets no warning. An
    ID or a prefix that matches on two hosts is a usage error that names
    each of them. `no host has that ID` (not found) prints only when each
    ready host answered not found; when a host failed, the command fails
    with the exit code of that host. `attach`, `goal attach` and
    `task attach` find the host that has the ID in the same way, and attach
    there. A read that every host answers prints one block for each host
    that answered, in registry order, headed by the host name, with an
    empty line between blocks; in JSON it prints an array, and each item has
    a `host` field (a payload that is not an object is its `value`). The
    command exits with the first exit code of a host that is not 0.
    `daemon logs` without `-f` prints the lines of each host that answered,
    each led by its host name. With only `local` in the registry, each form
    keeps the `host:` line, the heading and the `host` field.
47. A local-only command with `--host NAME` or `--host all` is a usage error
    that names its reason and `--host local`. These are the `skill`,
    `workflow` and `permissions` writes of synced settings (spec 037, rules
    22 to 28), `host ls`, which reads the registry of the local daemon,
    `daemon start`, `stop` and `restart`, `completions install` and
    `mcp serve`.
48. A host-owned write runs on the named host. `repo add PATH [--branch]`,
    `repo update ID --path` and `repo rm ID` are the host's own. A flag of a
    synced setting (`--description`, `--permission-mode`, `--workflow`,
    `--forge`, and `--branch` of `repo update`) stays refused on a named
    host, and the refusal names the flag.
48a. `daemon status --host NAME` shows that host's health and version only: no
    service manager, pid or TCP setting of this machine. `daemon logs --host
    NAME` prints that host's log, and fails with the reason when the host does
    not answer; it never reads the local log file. With `--host local` or
    without `--host`, both use the daemon of `--home` or `--endpoint`.
49. `query` accepts `--host NAME|all`. The local daemon serves it under
    `/v1/hosts/{host}` (spec 037, rule 20), so the CLI does not fan it out.
    A named host that is unknown or not ready ends with the usage exit code,
    as for every command; the message names the configured hosts, or gives
    the status. With `all`, `HOST` is the first column of a result that has
    the `host` label, and each warning of a host prints on stderr as
    `warning: <host>: <reason>`.
50. `host ls` prints name, icon, kind, status, endpoint, remote, sync (`in_sync`,
    `pending` or `failed`), missing (repositories the host lacks), skipped
    (learned permissions not pushed), error and sync_error. `--columns` selects
    them, and `--format json` prints the host objects unchanged. The ICON column
    prints the stored name or `-`. Other host references use names. Completion of
    `--host` reads the registry of the daemon that `--endpoint` on the command
    line names, and offers `local` and `all` when that daemon does not answer or
    lists only `local`. Completion of an ID reads the host that `--host NAME`
    names, and every ready host for `--host all`.
51. `host reconnect NAME|all` posts `/v1/hosts/{name}/reconnect` to the local
    daemon for the named host, or for each named host (every host but `local`)
    with `all`. It polls `GET /v1/hosts` until each host is `ready` or `down`,
    for at most `--timeout SECONDS` (default 30). It then prints one row per
    host with the columns of `host ls`, or the hosts as JSON with
    `--format json`. It exits 1 when a host is not `ready` at the end. `local`
    is a usage error. An unknown name is a usage error that lists the
    configured hosts. `all` with only `local` says that no named host is
    configured. `--host` on it is a usage error. Completion offers the named
    hosts and `all`.
52. `host add NAME --endpoint ENDPOINT [--remote REMOTE] [--color COLOR]
    [--icon NAME | --no-icon]` posts `/v1/hosts` with `{name, endpoint, remote?, color?, icon?}` to the local
    daemon and prints the new host's row, with the columns of `host ls`.
53. `host edit NAME [--endpoint ENDPOINT] [--remote REMOTE | --no-remote]
    [--color COLOR | --no-color] [--icon NAME | --no-icon]` patches `/v1/hosts/{name}` with only the
    given fields. `--no-remote`, `--no-color` and `--no-icon` send `null`. It prints the
    row. An edit with no flag is a usage error before any request.
54. `--color` of `host add` and `host edit` takes only the eight `HostColor`
    values, and completion offers them. It is the colour of the host, not the
    global output setting. `--endpoint` of these two commands is the address
    of the host, not of the daemon; the global `--endpoint` before the
    subcommand still selects the daemon. `--remote` and `--no-remote`, and
    `--color` and `--no-color`, exclude each other. The same applies to
    `--icon` and `--no-icon`. The daemon validates icon names (037, rule 56).
55. `host rm NAME` sends `DELETE /v1/hosts/{name}` and prints the removed
    name. Completion of `host edit` offers each host, and of `host rm` each
    host but `local`.
56. A daemon error of these commands prints its message and exits 1, whatever
    its status, a 404 or 409 included; `--format json` prints the daemon's
    error envelope. `--format json` prints the
    `HostDto` of `add` and `edit`, and `{"name": NAME}` for `rm`.
57. The three commands run on the local daemon of `--endpoint`.
    `--host all` is a usage error for them.
58. `task ls` carries a `HOST` column after `title` when one task of the
    list has a `host` other than `local`, or has `host_pending`. Without such a
    task the table keeps the columns it has without `HOST`.
59. A task with `host_unreachable` true shows its host followed by
    `(unreachable)` in the `HOST` column. A task with `host_pending` (037 rule
    133) shows `not chosen` there and as the host of `task inspect`.
59a. A command that needs all tasks reads every page of `GET /v1/tasks` (012)
    and puts them oldest first: `task ls`, `task inspect` and each other
    command that takes an id prefix, the task counts of `goal ls` and
    `goal inspect`, and the completion of a task id. No output says that the
    list has pages, and no task is cut from it.
60. `task ls --format json` prints the short rows of the list (012), and
    carries `host` and `host_unreachable` on each task. The description, the
    agents and the usage of each agent are in `task inspect --format json`.
61. With `--host all`, the `HOST` column is the daemon that answered, as rule
    46a says. The task's own host is a second column, `TASK HOST`. A host with
    no far task shows `local` in that column. In `--format json`, `host` is
    the daemon that answered and `task_host` the task's own host. A source
    projection and its worker response appear once, under the source host
    (`tests/task_hosts.rs::all_hosts_show_a_projected_task_once`).
62. `task create` takes its goal as an optional argument. With no goal it
    posts to `POST /v1/tasks` and creates a goal-less task; with a goal it
    creates the task in that goal as before.
63. With no goal, `--repo` (an id or a registered path) is required, and
    `--depends-on` is refused as a usage error that says a task with no goal
    has no other task to wait for. Nothing reaches the daemon.
64. With no goal, `--workflow NAME` is optional. With it, each `--agent
    STEP[:SKILLS]=MODEL[@EFFORT]` staffs one column, as with a goal. Without
    it, the task has no workflow and takes exactly one `--agent` with no
    column, written `=MODEL[@EFFORT]` or `:SKILLS=MODEL[@EFFORT]`. Any other
    count or an agent that names a column is a usage error.
65. With no goal, a named `--host` is sent in the request body to the local
    daemon, which runs the task there; without one, or with `local`, the body
    names no host. `--host all` is refused, as for any write.
66. `task ls --no-goal` lists only the tasks that have no goal, and conflicts
    with `--goal`.
67. `task move ID [--to HOST]` sends `POST /v1/tasks/{id}/move` with
    `MoveTaskRequest { host }`; without `--to`, the body names no host and the
    daemon picks one. On success it prints the task id and its new host. A
    refusal prints the daemon's reason and exits non-zero. A `409` with the
    code `move_pending` prints that the move finishes by itself when the old
    host answers, then the daemon's reason, and exits with the conflict code.
    `--to` completes to `local` and the configured hosts, never `all`.
68. The cost shows beside the tokens. `goal ls`, `task ls` and `session ls`
    print it after the token cell, such as `↑1.2M 89.1% ↓45k $1.42`.
    `goal inspect`, `task inspect` and `session inspect` print a `cost` line
    in the usage block, and the cost on each breakdown line.
    `ariadne_console::usage::cost` spells it as the desktop does (015 rule
    31a): `$1.42`, `<$0.01` below one cent, the units of the token counts
    from $1000, and `>$999T` past `$999T`. An estimated cost
    reads `~$1.42 est.`: the word says what the desktop says in a hover,
    which a terminal does not have. An empty cost prints nothing: no line and no zero. The JSON output carries
    `cache_write_input_tokens`, `cost_usd` and `cost_estimated` in each
    `usage` object (012).

69. `goal create` and `task create` with no goal accept an omitted
    `--title`. The daemon names work from its description (001 rule 27).
    A goal created from an issue can take its title from the issue.
    `task create <goal-id>` requires `--title`.

## Known gap

Live agent events contain no payload. `ariadne events -f` therefore cannot
derive a tool detail when their summary is empty.

The CLI test for `--seat` parses `orchestrator`, `agent` and `reviewer`, but
does not parse `keeper`. `Seat::Keeper` is a valid value. The core seat test
lists all four values. Add a CLI parser test before relying on this coverage.

## Acceptance criteria

- Rule 69: `cli/tests.rs::goal_and_standalone_task_titles_are_optional_but_goal_task_titles_are_required`.

- Each list and each block shows the cost beside the tokens, rule 68
  (`crates/ariadne-cli/tests/cost.rs::each_list_shows_the_cost_beside_the_tokens`,
  `::each_block_shows_the_cost_of_the_total_and_of_each_part`).
- An empty cost shows no figure and no zero, rule 68
  (`crates/ariadne-cli/tests/cost.rs::an_empty_cost_shows_no_figure_in_a_list_or_a_block`).
- The JSON output carries the three usage fields, rule 68
  (`crates/ariadne-cli/tests/cost.rs::the_json_of_each_command_carries_the_three_usage_fields`).
- The cost has one spelling, and an estimate has its mark, rule 68
  (`crates/ariadne-console/src/usage.rs::tests::a_cost_is_spelled_the_way_the_web_spells_it`,
  `::an_estimated_cost_carries_a_mark`).
- Rule 45, default decision model: `tests/ai_gateways.rs::default_reads_sets_and_clears_the_pair`
  and `::default_refuses_writes_to_other_hosts`. The output and model marker
  follow 042, rules 31 and 32.

- Rule 45, coding models: `tests/ai_gateways.rs::coding_shows_adds_and_removes_the_coding_models`
  and `::coding_writes_nothing_for_a_model_that_is_not_selected_or_another_host`.
  The commands follow 042, rule 37.

- `ariadne query` accepts instant and range flags, and refuses `--at` with
  `--since` and `--step` without `--since`
  (`cli/tests.rs::query_takes_instant_and_range_flags`,
  `::query_refuses_at_with_since_and_step_without_since`).

- `permissions learned` provides list, show and remove commands, and `add`
  and `edit` do not parse
  (`cli/tests.rs::every_learned_permissions_verb_parses_and_add_and_edit_are_gone`).
- `list` and `show` print the level, the family, the key and the scope,
  and `show` the raw input
  (`commands::permissions::tests::learned_list_and_show_print_the_new_fields`).
- `scope` parses `all` and `repository` and refuses any other value locally
  (`cli/tests.rs::permissions_learned_scope_parses_and_refuses_a_bad_value_locally`),
  sends `{"scope": "all"}` and nothing else
  (`commands::permissions::tests::scope_sends_the_new_scope_and_nothing_else`),
  and prints the daemon's refusal of an unknown id whole
  (`::scope_prints_the_daemons_not_found_refusal`).

- The command tree is well formed and every command is classified
  (`cli/tests.rs::the_command_tree_is_well_formed`,
  `::every_command_in_the_tree_is_classified`).
- Both transcript commands advertise and parse their three filters
  (`cli/tests.rs::transcript_filters_are_pinned_on_both_log_commands`).
- The root and every group are one help-screen shape
  (`::the_root_and_every_group_are_one_help_screen_shape`), and no help screen
  leaks the endpoint (`::no_help_screen_leaks_the_endpoint_of_the_shell_it_runs_in`).
- `--format` and the listing flags are advertised exactly where they are
  honoured (`::format_is_advertised_exactly_where_it_is_honored`,
  `::the_listing_flags_are_advertised_exactly_where_they_are_honored`), and
  parse on either side (`::the_display_flags_parse_on_either_side_of_the_subcommand`).
- A status is spelled in kebab or snake, and so is every other enum a flag
  takes — `--seat` and `repo add --permission-mode` among them, `ai`
  included, while `task create` takes no permission mode; several statuses
  ride on one flag, a non-status lists the six real ones, and a retired
  status word is one of them
  (`::a_status_is_spelled_in_kebab_or_in_snake`, `::several_statuses_ride_on_one_flag`,
  `::a_status_that_is_no_spelling_of_one_lists_the_real_ones`,
  `::repo_add_permission_mode_ai_parses`).
- A model and an effort can be chosen for every agent on the line
  (`cli/tests.rs::a_model_can_be_chosen_for_every_agent_on_the_line`,
  `::an_effort_can_be_chosen_beside_every_model`).
- Model and effort misuse is a usage error
  (`::a_model_naming_no_agent_is_a_usage_error`,
  `::an_effort_that_says_nothing_is_a_usage_error`,
  `::an_agent_slot_that_names_no_real_agent_is_a_usage_error`), and so is a line
  with no model (`::a_line_with_no_model_is_a_usage_error`), while an agent id
  is the daemon's to check (`::an_agent_id_is_the_daemons_to_check`).
- `models ls` narrows to an agent and `models show` takes and refuses a model
  the way `--model` does
  (`cli/tests.rs::models_ls_takes_an_agent_to_narrow_the_catalogue`,
  `::models_show_takes_a_model_in_the_spelling_dash_dash_model_takes`).
- `models rank` takes each of the ranks or `--clear` in place of one, and
  refuses an unknown word by name and naming neither
  (`cli/tests.rs::models_rank_takes_each_of_the_ranks_or_clears_it`,
  `::models_rank_refuses_an_unknown_word_and_naming_neither_rank_nor_clear`).
  Setting a rank puts the id and the rank whole, `--clear` puts a `null`
  rank, and an unknown model id keeps the daemon's own refusal
  (`models.rs::rank_puts_the_id_and_the_rank_to_the_daemon`,
  `::rank_clear_puts_a_null_rank_to_the_daemon`,
  `::rank_keeps_the_daemons_refusal_of_an_unknown_model`).
- A row's rank is its word, or a dash for a model nobody ranked
  (`models.rs::the_rank_word_names_the_rank_or_dashes_when_there_is_none`,
  `::a_row_stars_the_default_effort_and_dashes_what_is_unsaid`).
- Completion offers the efforts an entry lists and no others
  (`complete.rs::an_entry_offers_the_efforts_it_lists_and_no_others`).
- Only a terminal on both ends gets the full-screen console
  (`console/terminal.rs::only_a_terminal_on_both_ends_gets_the_full_screen_console`),
  and the plain line protocol is behind it
  (`console.rs::a_piped_console_prints_a_line_for_each_finished_item_and_sends_a_line_as_a_prompt`,
  `::a_piped_console_numbers_a_permission_and_sends_the_option_chosen`).
- `ariadne events` derives a recorded tool call's detail from its tool and
  first argument when the summary is empty, derives a tool result from its
  opener, and preserves a non-empty summary
  (`commands/events.rs::a_tool_call_without_a_summary_names_its_first_argument`,
  `::a_tool_result_uses_its_openers_name_and_first_argument`,
  `::an_unpaired_tool_result_never_prints_its_call_id`,
  `::an_agent_event_keeps_its_summary`). It spells the AI permission subject
  `ai permissions` (`::an_ai_permissions_event_names_its_subject`), and its
  snapshot is the newest page of the listing, printed oldest first
  (`::the_snapshot_asks_for_the_newest_page_and_prints_it_oldest_first`).
- `task history` paints `from` and `to`, and a row carries a dash for a
  transition with no reason
  (`commands/task.rs::history_paints_the_from_and_to_statuses`,
  `::a_history_row_carries_the_transition_and_a_dash_for_no_reason`).
- A failure is one line, attach hints stay on that line, and JSON keeps the
  envelope (`error.rs::a_bare_message_is_the_whole_line`,
  `::an_attach_failure_is_one_line_with_recovery_commands`,
  `::a_local_failure_reads_as_context_then_cause`,
  `::json_output_keeps_the_machine_readable_half`), with an exit code per kind
  (`::every_kind_of_failure_has_an_exit_code_of_its_own`).
- Completion candidates come out newest first and live sessions first
  (`complete.rs::candidates_come_out_newest_first`,
  `::attaching_offers_live_sessions_first_and_ended_ones_last`).
- `doctor` answers for a database from before the squashed schema
  (`checks.rs::a_database_from_before_the_squash_fails_the_check`).
- `doctor` reports every registry agent, the tools a session and a published
  task need, and a worktree root it cannot write
  (`doctor.rs::every_registry_agent_is_reported_with_what_discovery_made_of_it`,
  `::the_tools_a_session_and_a_published_task_need_are_reported`,
  `::a_worktree_root_the_daemon_cannot_write_is_reported_as_such`,
  `commands/doctor/agents.rs::the_daemon_report_is_read_for_its_tools_the_same_way`), with
  details truncated to a narrow terminal unless `--no-trunc` asks for them
  whole (`commands/doctor.rs::a_narrow_terminal_truncates_doctor_details`,
  `::no_trunc_keeps_doctor_details_and_columns_whole`).
- `doctor` reports ACP probe rejections and degraded capabilities
  (`commands/doctor/agents.rs::acp_probe_results_show_rejections_and_gaps`),
  and fails only where no agent is ready
  (`::no_ready_agent_fails_the_report_and_one_is_enough`).
- `doctor` reports the three states of the AI permission model without ever
  failing on it
  (`commands/doctor/agents.rs::ai_permissions_reports_its_three_states_and_never_fails`).
- Every `permissions ai` verb parses, the group prints help, the former flat
  commands are refused, `set` with no flag is a usage error, and a bad
  threshold is refused locally in the daemon's own words
  (`cli/tests.rs::every_permissions_verb_parses`,
  `::permissions_group_prints_help_and_refuses_the_old_flat_commands`,
  `::permissions_set_with_no_flag_is_a_usage_error`,
  `::permissions_set_refuses_a_bad_threshold_locally`).
- `set` on a named host is refused, and `show --host all` prints a block per
  host (`tests/hosts.rs::ai_permissions_are_written_on_local_and_shown_on_every_host`).
- `permissions ai test` parses its request, rejects invalid JSON locally, and
  prints its score line and JSON response
  (`cli/tests.rs::every_permissions_verb_parses`,
  `::permissions_test_refuses_bad_json_locally`,
  `commands/permissions.rs::tests::test_prints_the_score_line_and_names_no_answer`).
- `show` renders the gateway, the model, the source, the state and the reason,
  `--use-default` sends two nulls
  (`commands/permissions.rs::set_use_default_clears_the_gateway_and_the_model`);
  each change
  sends only its own fields and ends on the state, and a refusal prints whole
  (`commands/permissions.rs::show_prints_the_gateway_the_model_the_state_and_the_reason`,
  `::enable_sends_enabled_true_and_nothing_else`,
  `::set_gateway_and_model_sends_both_fields_and_nothing_else`,
  `::set_thresholds_sends_both_fields_and_nothing_else`,
  `::a_change_ends_on_the_state_and_its_reason`,
  `::enable_prints_why_the_daemon_refuses_the_model`).
- An `ai_disabled` refusal keeps the daemon's message and adds the command
  that answers it, on `permissions` and on `repo add|update
  --permission-mode ai` alike
  (`commands/permissions.rs::test_keeps_the_daemons_message_and_adds_the_hint_on_ai_disabled`,
  `ariadne-client/src/lib.rs::an_ai_refusal_carries_the_command_that_answers_it`).
- A bodyless route's `204`, and a `200` with an empty body alike, read as
  success with nothing decoded; a JSON route's malformed body still reads as
  a decode error; and a bodyless route that fails keeps the daemon's error
  envelope
  (`ariadne-client/src/lib.rs::a_204_with_no_body_is_a_bodyless_success`,
  `::a_200_with_an_empty_body_is_a_bodyless_success_too`,
  `::a_malformed_body_on_a_json_operation_is_a_decode_error`,
  `::a_failed_bodyless_operation_keeps_the_daemons_error`).
- A git below the floor is a warning that names what it cannot do, and a
  version line is read down to its major and minor
  (`checks.rs::a_git_below_the_floor_is_a_warning_about_repositories_with_no_commits`,
  `::a_version_line_reads_down_to_its_major_and_minor`).
- The skill listing marks an orchestrator-only skill
  (`skill.rs::a_listing_marks_an_orchestrator_only_skill`).
- Every `workflow` verb parses and is classified
  (`cli/tests.rs::every_workflow_verb_parses_and_is_classified`); `--format`
  and the listing flags are advertised exactly where they are honoured, with
  `workflow ls` a listing and `workflow show` paged, by the same checks as
  every other command
  (`cli/tests.rs::format_is_advertised_exactly_where_it_is_honored`,
  `::the_listing_flags_are_advertised_exactly_where_they_are_honored`).
- `workflow ls` joins a workflow's columns and marks a built-in; `create` and
  `update` read a file and stdin and send `{document}`; `check` reads a
  `workflow_invalid` refusal's line out of its `details` and exits as a
  usage error, and reads back the columns of a document that parses
  (`commands/workflow.rs::the_columns_label_joins_their_titles`,
  `::a_listing_marks_a_built_in_with_the_shared_boolean_wording`,
  `::create_and_update_send_the_document_whole_and_nothing_else`,
  `::check_prints_the_line_of_a_refusal_as_a_usage_error`,
  `::check_reads_back_the_columns_of_a_good_document`).
- `goal create --workflow` sends the name, and `--landing` does not parse
  (`cli/tests.rs::goal_create_workflow_sends_the_name_and_landing_is_gone`).
  `repo add --workflow` and `repo update --workflow` send `default_workflow`,
  and `repo ls` and `repo inspect` show it
  (`commands/repo.rs::repo_add_and_update_take_the_workflow_flag`).
- `--agent STEP[:SKILLS]=MODEL[@EFFORT]` stages one workflow column; the
  skills half is optional, and left out the column stages its own. `task
  create` sends one `agents` entry per `--agent`; `task update --agent`
  replaces the whole staffing, and `--author`, `--reviewer`,
  `--no-reviewer`, `task update --model` and `task update --effort` do not
  parse
  (`cli/tests.rs::an_agent_slot_names_its_column_skills_model_and_effort`,
  `commands/task/edit.rs::an_agent_slot_names_its_column_skills_model_and_effort`,
  `::only_the_flags_that_were_given_reach_the_daemon`).
- No help screen names an author, a reviewer or a landing
  (`cli/tests.rs::no_help_screen_names_an_author_a_reviewer_or_a_landing`).
- `task ls` carries a `step` column after `status`, and `--step` narrows the
  list to it client-side; `task inspect` prints a stepped task's `workflow`,
  `step`, and one line per column — its skills, its pin and its session,
  unstaffed columns included; `task history` paints the column a move left
  and the one it entered beside the statuses
  (`commands/task.rs::step_narrows_the_list_to_the_named_column`,
  `::a_task_lists_its_workflow_and_every_columns_agent`,
  `::a_history_row_paints_the_columns_a_move_crossed`).
- Worker task inspection uses its saved workflow without a worker goal
  (`tests/task_hosts.rs::inspect_remote_task_without_a_worker_goal`,
  `::worker_task_list_resolves_a_saved_source_goal_prefix`).
- `goal ls` prints non-cancelled task progress and failed and stalled marks;
  `goal inspect` prints the lane task summary and aligns continuation lines
  under its value column (`commands/goal.rs::a_mixed_goals_task_counts_match_its_lane`,
  `::goal_inspect_continuations_align_under_the_longest_key`).
- The session ID of a far task resolves with no list read
  (`commands/resolve.rs::a_far_session_id_resolves_without_a_lookup`).
- A session that attach revived is killed when its console closes with no
  turn running (including on SIGHUP, SIGTERM, or a closed terminal, on both a
  terminal and a piped stdin), and is left alone with a turn running, with a
  message waiting, once it has ended by itself, or when it was already live
  before the attach
  (`commands/attach.rs::a_revived_session_ends_with_its_console_unless_it_is_at_work`,
  `commands/attach.rs::attach_any_ends_a_revived_session_and_leaves_a_live_one`,
  `commands/attach.rs::a_close_signal_cancels_the_revived_console_and_kills_the_session`,
  `tests/attach.rs::a_revived_console_kills_the_session_on_sighup_and_sigterm`,
  `tests/attach.rs::a_revived_piped_console_exits_and_kills_on_sighup_and_sigterm`).
- `task attach --step` resolves the named column's session whether or not it
  is the task's current one; without it, attach, logs and the revive pick
  the current column's session with the sessions of two columns live and
  the left column listed first; `--seat` parses every seat word
  (`commands/attach.rs::resolve_step_finds_the_named_columns_session`,
  `::resolve_live_and_revive_pick_the_current_columns_session`,
  `cli/tests.rs::a_filter_takes_only_the_values_the_daemon_knows`,
  `ariadne-core/src/lib.rs::the_seats_are_the_orchestrator_the_agent_the_reviewer_the_keeper_and_the_explainer`).
- `--watch` is advertised on exactly `task ls`, `goal ls`, `session ls` and
  `attention`, and nowhere else
  (`cli/tests.rs::the_watch_flag_is_advertised_exactly_where_it_is_honored`,
  `commands/goal.rs::goal_watch_responds_when_a_task_changes`).
- Several row groups are fitted together, and drop and cut the same columns
  (`table.rs::columns_are_fitted_once_across_every_group`,
  `::every_group_drops_and_cuts_the_same_columns`).
- A `--columns` naming no column fails before anything prints
  (`table.rs::a_bad_column_is_refused_before_a_group_is_rendered`,
  `attention.rs::a_bad_columns_flag_is_refused_before_any_table`).
- A section heading and a column header share one style
  (`table.rs::a_header_is_printed_in_the_one_heading_style`).
- `ariadne attention` keeps its JSON envelope and counts only daemon items.
  Table output keeps incomplete-read warnings; quiet output prints only daemon
  IDs and still fails on incomplete reads
  (`crates/ariadne-cli/tests/attention.rs::incomplete_json_contains_only_daemon_items_and_their_count`,
  `::incomplete_table_omits_dismissed_and_dead_rows_but_keeps_the_warning`,
  `::incomplete_quiet_output_names_only_daemon_items_and_still_fails`).
  Only table output validates `--columns`
  (`commands/attention.rs::a_columns_flag_is_refused_only_where_a_table_is_printed`).
- Selected attention columns contain only the requested fields, in the requested
  order. Partial reads keep their warning. Quiet and JSON output ignore column
  selection, and an unknown table column fails without output
  (`crates/ariadne-cli/tests/attention.rs::selecting_only_ids_omits_attention_details_and_keeps_partial_warnings`,
  `::selected_attention_columns_follow_the_requested_order`,
  `::quiet_and_json_output_still_ignore_column_selection`,
  `::an_unknown_table_column_still_fails_without_output`).
- Mutation lines and empty listings share their output forms
  (`output.rs::quiet_mutations_print_only_the_id`,
  `::an_empty_state_puts_the_next_command_on_its_own_line`).
- Quiet output parses on mutations (`cli/tests.rs::quiet_parses_after_a_mutation`).
- Inspect keys contain no underscores
  (`task.rs::the_inspect_block_types_its_id_title_and_status`).
- Session and model subject columns use `title`, and model booleans use
  `yes` or `no` (`models.rs::the_description_drops_before_the_efforts_do`,
  `::a_row_stars_the_default_effort_and_dashes_what_is_unsaid`).
- An agent seat with a workflow column names both, and every other seat
  names only itself, in `session inspect`, `session kill`'s confirmation and
  the `seat` column of `session ls`, which reads the column off the task
  behind each row rather than off the listing's own DTO
  (`session.rs::an_agent_seat_with_a_step_names_the_step_beside_it`,
  `::an_orchestrator_seat_names_no_step`,
  `::a_column_agents_row_names_its_step_beside_its_seat`,
  `::an_orchestrators_row_names_only_its_seat`,
  `::step_labels_reads_each_tasks_agents`).
- `session inspect` shows a reported context window with compact token counts
  (`session.rs::the_inspect_block_shows_the_reported_context_window`).
- `agent update` takes flags, a clear or a reset but only one, and keeps a
  flag that looks like a flag as it is
  (`cli/tests.rs::updating_an_agent_takes_flags_or_clear_or_reset_but_only_one`,
  `::an_agent_flag_that_looks_like_a_flag_is_taken_as_it_is`), and its
  listing keeps the `agent` column name
  (`agent.rs::the_agent_keeps_the_agent_column_name`). `agent refresh` is in
  the command tree, calls its reprobe endpoint once, and preserves a rejected
  agent's reason (`cli/tests.rs::refresh_reprobes_every_agent`,
  `agent.rs::refresh_calls_the_reprobe_endpoint_once`,
  `::a_rejected_agent_keeps_its_reason_in_the_refresh_row`).
- `session ls` sends every combined-session filter and page flag with UTC date
  bounds, follows all pages without repeating a session, prints the count and
  reusable next-page command only when one exists, and refuses `--all` with
  `--cursor` (`session.rs::every_session_flag_reaches_its_query_parameter`,
  `::a_date_is_the_utc_day_boundary_for_session_listing`,
  `::all_fetches_every_page_and_keeps_each_session_once`,
  `::a_next_cursor_prints_the_session_command_for_the_next_page`,
  `::an_ariadne_row_keeps_its_agent_model_and_token_columns`,
  `::columns_select_the_model_by_header_name`,
  `::pull_request_reaches_its_own_query_parameter`,
  `cli/tests.rs::session_ls_takes_filters_pages_and_all`,
  `::session_ls_all_and_cursor_are_exclusive`).
- Rule 27. A piped console prints one line for each finished item, numbers
  a waiting permission, and sends each line read as a prompt or the option
  chosen
  (`commands/console.rs::a_piped_console_prints_a_line_for_each_finished_item_and_sends_a_line_as_a_prompt`,
  `::a_piped_console_numbers_a_permission_and_sends_the_option_chosen`,
  `::a_number_after_another_client_answered_the_permission_is_a_prompt`,
  `ariadne-console::trajectory::print::tests::the_line_form_puts_each_item_on_one_line`,
  `::a_permission_prints_its_options_while_it_waits_and_its_answer_once_answered`);
  `session send` takes an id and the text
  (`cli/tests.rs::session_send_takes_an_id_and_the_text_to_send`);
  `session switch` posts its pin and prints the returned session, while
  `default` is refused locally
  (`session.rs::switch_posts_the_pin_and_returns_the_new_session`,
  `cli/tests.rs::session_switch_requires_a_model_and_accepts_effort_default`).
- Rule 27. A log prints each turn as its prompt, one activity line and its
  answer, and with `--steps` each step under it
  (`commands/console.rs::a_log_prints_each_turn_folded_and_with_steps_each_step_under_it`,
  `ariadne-console::trajectory::print::tests::a_turn_prints_its_prompt_one_activity_line_and_its_answer`,
  `::given_steps_a_turn_prints_each_under_it_and_no_count_of_hidden_attention`).
  A turn shows its attention and counts the attention it does not show
  (`ariadne-console::trajectory::print::tests::a_turn_shows_its_attention_and_counts_the_attention_it_does_not_show`).
- Rule 27. `--kind`, `--tail` and `--since`
  (`commands/transcript.rs::tests::kind_keeps_the_steps_of_the_kinds_it_names`,
  `::tail_keeps_the_last_turns_and_since_the_turns_at_or_after_it`,
  `commands/console.rs::tail_reads_older_pages_until_it_has_its_turns`,
  `::kind_narrows_the_attention_a_folded_turn_shows`,
  `::a_follow_reads_the_older_turns_its_tail_reaches`).
  `--format json` prints one typed turn in each line
  (`commands/console.rs::json_prints_one_typed_turn_in_each_line`,
  `commands/transcript.rs::tests::a_json_turn_carries_its_steps_or_counts_them`),
  and so does a JSON follow, each turn with its steps under `--steps`
  (`commands/console.rs::a_json_follow_prints_one_typed_turn_in_each_line_with_its_steps`).
- Rule 27. `-f` prints each finished item one time, also after a reconnect,
  and leaves out the turns `--tail` does not keep
  (`commands/console.rs::a_follow_prints_each_finished_item_once_also_after_a_reconnect`,
  `::a_reconnect_prints_the_turns_that_came_and_went_while_the_stream_was_down`,
  `::a_question_that_closes_while_the_stream_is_down_prints_its_close_after_the_reconnect`,
  `::a_question_that_closes_on_the_live_stream_after_its_turn_closed_prints_its_close`,
  `::the_first_step_of_a_starting_session_prints_under_its_turn`,
  `::a_json_follow_keeps_the_first_step_of_a_starting_session_in_its_turn`,
  `::a_piped_console_prints_the_first_step_of_a_starting_session`,
  `commands/transcript.rs::tests::a_step_before_a_header_that_comes_closed_prints_in_its_turn`,
  `ariadne-console::trajectory::view::tests::a_step_before_the_header_of_its_turn_joins_the_turn_when_it_comes`,
  `ariadne-console::trajectory::view::tests::an_answer_on_a_closed_turn_names_the_step_it_takes_out_of_attention`,
  `ariadne-console::trajectory::print::tests::an_owner_line_names_a_turn_by_its_time_and_the_start_of_its_prompt`,
  `commands/transcript.rs::tests::a_follow_prints_each_item_once_across_snapshots`,
  `::a_diagnosis_that_comes_after_a_printed_error_prints_once`,
  `::a_follow_leaves_out_the_turns_tail_does_not_keep`). The client view
  applies each op of an update, refuses a skipped revision, and shows a
  step before a later op closes its turn
  (`ariadne-console::trajectory::view::tests::a_view_applies_each_op_of_an_update_to_its_snapshot`,
  `::an_update_that_skips_a_revision_is_a_gap_and_changes_nothing`,
  `::a_turn_upsert_keeps_the_steps_of_a_running_turn_and_drops_those_of_a_closed_one`,
  `::an_answer_takes_a_permission_out_of_attention`,
  `::apply_each_shows_a_step_before_a_later_op_closes_its_turn`,
  `ariadne-console::trajectory::print::tests::a_step_is_settled_once_it_stops_changing`).
  The client reads the trajectory routes with their query
  (`ariadne-client::tests::a_trajectory_page_sends_its_route_and_the_given_query`,
  `::a_query_with_no_field_given_leaves_the_path_as_it_is`).
- `pr review` sends the asking pin whole and the stop body alone
  (`commands/pr.rs::pr_review_sends_the_ask_body_with_its_pin_and_the_stop_body_alone`),
  and is refused, naming `--model`, with no model and no `--stop`
  (`::pr_review_with_no_model_and_no_stop_is_refused`). `--stop`
  conflicts with every asking flag, and `--model default` is refused
  (`::pr_review_refuses_stop_combined_with_an_asking_flag_and_a_bare_default_model`).
  `pr inspect` prints a fixed reading order of lowercase keys, the body last
  (`::pr_inspect_prints_readable_keys_in_order_with_the_body_last`), and
  `pr ls` carries the branches and the session
  (`::pr_ls_shows_the_branches_and_session_columns`).

- Completion follows the typed `--endpoint` and `--host`, rule 50: host names,
  the `local` and `all` fallback, one named host and `all`
  (`tests/hosts.rs::completion_reads_the_typed_endpoint_and_the_typed_host`).
- Host names differ from endpoints, rule 43 (`cli/tests.rs::host_names_are_distinct_from_endpoints`).
- The help of `--host`, rule 43
  (`cli/tests.rs::host_help_names_local_a_host_name_and_all_for_reads`).
- Each command path declares one kind, rule 45
  (`hosts.rs::tests::every_command_declares_one_kind`,
  `::reads_that_every_host_answers_are_not_writes`,
  `::a_tunnel_switch_is_a_synced_setting_and_the_bare_tunnel_a_read`).
- Registry routing and guards hold, rules 44, 46, 47 to 48a and 50
  (`tests/hosts.rs::named_hosts_and_guards_use_the_local_registry`,
  `::each_command_takes_the_hosts_of_its_kind`).
- A list with `--host all` is one list of every ready host, rules 46 and 46a:
  one aligned table led by `HOST`, one summary line, `-q`, the JSON page
  with its summed `total` and a `next_cursor` for each host, a warning for a
  host that is down or has no endpoint, an ID filter that one host lacks or
  every host lacks, the refused `--cursor`, the `attention` bullets with
  their host, one empty note, and both hosts read at the same time
  (`tests/hosts.rs::all_draws_one_list_of_every_ready_host`); `local` alone
  keeps the column and the field
  (`::all_with_local_alone_keeps_the_host_column_and_field`); the table, the
  bullets, the hints and the JSON merge
  (`output/listing.rs::tests::every_host_is_one_table_led_by_host_and_aligned_across_hosts`,
  `::columns_keep_host_first`, `::one_summary_counts_every_host_and_is_no_row`,
  `::an_empty_list_on_every_host_prints_the_one_empty_note`,
  `::a_hint_names_its_host_and_a_legend_prints_one_time`,
  `::quiet_prints_only_ids_of_every_host`,
  `::a_section_names_the_host_of_each_item_and_on_each_command`,
  `::one_host_without_a_name_prints_the_list_as_it_was`,
  `::json_keeps_the_form_of_one_host`).
- A read that is not a list with `--host all`, rule 46b: a read of one ID
  names its host, warns with the true error of a host that fails, refuses
  an ID on two hosts, and is on no host only when each ready host lacks it
  (`tests/hosts.rs::all_reads_one_id_on_the_host_that_has_it`); a read that
  every host answers prints a block or a JSON item for each host, and
  `daemon logs` leads each line with its host
  (`::all_reads_each_host_in_one_block_per_host`); a document piped to
  `workflow check` reaches each host
  (`::all_reads_each_host_gives_a_piped_document_to_each_host`); `attach` warns for a host
  that is down and refuses a prefix on two hosts
  (`::all_attach_refuses_a_prefix_on_two_hosts`); `local` alone keeps the
  host (`::all_reads_with_local_alone_keep_the_host`); `permissions ai show`
  keeps its blocks
  (`::ai_permissions_are_written_on_local_and_shown_on_every_host`).
- Concurrent streams carry both host names before either closes, rule 46
  (`tests/hosts.rs::all_forwards_a_stream_before_it_ends`).
- Watched attention merges snapshots and redraws after an event, rule 46
  (`tests/hosts.rs::watched_attention_merges_ready_hosts_before_streams_end`).
- A failed watch snapshot warns once, stops requests to that host, and
  ignores its later disconnect, and exits on Ctrl-C after redraws, rule 46
  (`tests/hosts.rs::watched_snapshot_failure_warns_once_and_stops_reading_that_host`).
- Daemon log streams label both hosts, warn once for unavailable and dropped
  hosts, and stop on Ctrl-C, rule 46
  (`tests/hosts.rs::daemon_follow_keeps_other_hosts_after_a_drop_and_stops_on_interrupt`,
  `::a_follow_of_many_hosts_names_each_one_whose_stream_ends`).
- Rule 50 columns (`tests/hosts.rs::host_ls_shows_remote_and_sync_state_of_each_host`).
- Rule 48a on `status` and `logs` of a named host
  (`tests/hosts.rs::daemon_status_and_logs_on_a_named_host_show_only_that_host`)
  and of `local` with `--home`
  (`tests/hosts.rs::daemon_status_and_logs_on_local_use_the_daemon_of_the_given_home`).
- Rule 51 posts for one host, or for each named host, and prints its rows
  (`tests/hosts.rs::reconnect_one_host_posts_for_it_and_prints_its_row`,
  `::reconnect_all_posts_for_each_named_host_and_fails_while_one_is_down`);
  JSON and the timeout
  (`::reconnect_json_prints_the_hosts_and_a_slow_host_fails_after_the_timeout`);
  the refusals
  (`::reconnect_refuses_local_unknown_names_and_host_selection`,
  `::reconnect_all_with_only_local_says_no_named_host_is_configured`);
  completion (`complete.rs::tests::reconnect_offers_the_named_hosts_and_all_but_not_local`).
- Rule 52 (`tests/hosts.rs::host_add_posts_the_host_and_prints_its_row`).
- Rule 53 (`tests/hosts.rs::host_edit_patches_only_the_given_fields_and_null_clears`,
  `::host_edit_with_no_flag_is_refused_before_any_request`).
- Rule 54 (`tests/hosts.rs::host_flags_refuse_a_colour_outside_the_eight_and_a_clashing_pair`,
  `cli/tests.rs::the_host_colour_flag_offers_exactly_the_eight_host_colours`).
- Rule 55 (`tests/hosts.rs::host_rm_deletes_the_host_and_prints_its_name`,
  `complete.rs::tests::edit_offers_every_host_and_rm_all_but_local`).
- Rule 56 (`tests/hosts.rs::host_writes_print_the_daemon_error_and_json_prints_the_dto`).
- Rule 57 (`tests/hosts.rs::host_writes_refuse_host_all_and_run_on_local_for_host_local`).
- Rule 49 (`tests/hosts.rs::query_host_all_reads_the_merged_answer_and_prints_a_host_column`,
  `tests/hosts.rs::query_on_an_unknown_or_unready_host_is_a_usage_error`,
  `commands/query.rs::tests::host_all_puts_the_host_column_first`,
  `commands/query.rs::tests::a_host_moves_the_route_under_the_hosts_prefix`).

- `task ls` carries a `HOST` column after `title` when one task of the list
  runs on another host or has no host yet, and keeps its columns without one,
  rule 58
  (`crates/ariadne-cli/tests/task_hosts.rs::a_far_task_adds_a_host_column_after_the_title`,
  `::a_task_with_no_host_yet_adds_the_host_column`,
  `::a_list_without_a_far_task_keeps_its_columns`).
- A task with `host_unreachable` true shows `(unreachable)` after its host,
  rule 59
  (`crates/ariadne-cli/tests/task_hosts.rs::a_far_task_on_an_unreachable_host_is_marked`).
- A task with no host yet shows `not chosen`, rule 59
  (`commands/task.rs::a_task_with_no_host_yet_says_so`).
- Every page of the task list is read, a task that two pages hold is given
  once, and the tasks are oldest first, rule 59a
  (`crates/ariadne-client/src/lib.rs::tests::every_page_of_the_task_list_is_read`).
- `task ls --format json` carries `host` and `host_unreachable` on each task,
  rule 60
  (`crates/ariadne-cli/tests/task_hosts.rs::json_carries_the_host_and_the_unreachable_flag_of_each_task`).
- With `--host all`, `HOST` is the answering daemon and `TASK HOST` the task's
  own host, rule 61
  (`crates/ariadne-cli/tests/task_hosts.rs::all_hosts_keep_the_daemon_host_first_and_name_each_task_host_second`).
- With `--host all`, JSON keeps the task's own host as `task_host`, rule 61
  (`crates/ariadne-cli/src/output/listing.rs::tests::json_keeps_the_host_an_item_already_names`).

- `task create` with no goal and no workflow posts one agent with no column
  and no host, rule 62 to 64
  (`crates/ariadne-cli/tests/task_create.rs::a_task_with_no_goal_and_no_workflow_is_staffed_by_one_stepless_agent`).
- With a workflow and `--host`, the body carries both, rules 64 and 65
  (`crates/ariadne-cli/tests/task_create.rs::a_workflow_staffs_each_column_and_a_host_goes_in_the_body`).
- A goal-less create refuses a missing `--repo`, `--depends-on`, a wrong agent
  count, a column named with no workflow, and a workflow with a column-less
  agent, and sends nothing, rules 63 and 64
  (`crates/ariadne-cli/tests/task_create.rs::a_task_with_no_goal_refuses_what_it_cannot_take`).
- A create with a goal is unchanged, rule 62
  (`crates/ariadne-cli/tests/task_create.rs::a_task_in_a_goal_is_created_as_before`).
- The `--agent` of `task create` may omit the column; that of `task update`
  may not, rule 64
  (`crates/ariadne-cli/src/commands/task/edit.rs::tests::a_create_agent_may_leave_the_column_out_and_an_update_agent_may_not`).
- `task move` posts the chosen host, or none, and prints the task and its
  host, rule 67
  (`crates/ariadne-cli/tests/task_hosts.rs::move_to_a_host_posts_that_host_and_prints_the_task_and_its_host`,
  `crates/ariadne-cli/tests/task_hosts.rs::move_without_to_posts_no_host_and_prints_the_host_the_daemon_chose`).
- A refused move prints the reason and exits non-zero, rule 67
  (`crates/ariadne-cli/tests/task_hosts.rs::a_refused_move_prints_the_reason_and_exits_non_zero`).
- A `move_pending` answer says the move finishes by itself and exits with the
  conflict code, rule 67
  (`crates/ariadne-cli/tests/task_hosts.rs::a_pending_move_says_it_finishes_by_itself_and_exits_with_the_conflict_code`).
- `task move --to` completes to hosts and never to `all`, rule 67
  (`crates/ariadne-cli/src/complete.rs::tests::move_offers_local_and_each_host_but_not_all`).
- `task ls --no-goal` asks for the goal-less tasks, rule 66
  (`crates/ariadne-cli/tests/task_create.rs::ls_no_goal_asks_for_the_goal_less_tasks`).
- `task ls --goal G --no-goal` is a usage error, rule 66
  (`crates/ariadne-cli/tests/task_create.rs::ls_refuses_a_goal_together_with_no_goal`).
- With `--host local`, the create body names no host, rule 65
  (`crates/ariadne-cli/tests/task_create.rs::the_local_host_sends_no_host_in_the_body`).

## Sources

`crates/ariadne-cli/src/cli.rs`, `crates/ariadne-cli/src/commands/`,
`crates/ariadne-cli/src/error.rs`, `crates/ariadne-cli/src/complete.rs`,
`crates/ariadne-cli/src/output/`, `crates/ariadne-client/src/lib.rs`.
