# Ariadne Desktop

Desktop client for `ariadned`. A [Tauri 2](https://v2.tauri.app) window around a
Vite + React + TypeScript app. The goals board is one dense table of
tasks, with named columns that hide by the board's own width. Its `Group`
control puts the rows under their goals, in sections by state, or in one flat
list, and its `Tree` switch puts a task under one it depends on. Its
"New" menu creates a goal or a task with no goal. The Workflows screen edits
the catalog — shipped and
your own, each with a document editor and a live kanban preview. The
Dashboards screen embeds a Perses dashboard, over the daemon's own Prometheus and Loki
APIs — [`dashboard/`](dashboard) is its own package, on React 18, built
separately and served same-origin under `/dashboard/`.

The UI is a **pure REST/SSE client of the daemon's TCP listener** — exactly what
the CLI is, over HTTP instead of a unix socket. It never links against the
daemon crates and there are no Tauri commands: everything it shows comes from
`http://<tcp_listen>/v1/...` and the live event stream. The listener stays on
loopback. The packaged app and Vite development tab are allowed by default;
add another browser tab's origin to `tcp_allowed_origins`.

Changing code here? See [`AGENTS.md`](AGENTS.md) for the layout and engineering
conventions.

## Running it

The daemon must be listening on TCP, which is off by default. Add it to
`~/.ariadne/config.toml` and restart the daemon:

```toml
tcp_listen = "127.0.0.1:7676"
# tcp_allowed_origins = ["https://console.example"]
```

Then, from `ui/`:

```sh
npm install
npm run tauri dev      # desktop window (starts the Vite dev server itself)
npm run dev            # or just the web app, http://localhost:1420
npm run tauri build    # packaged app + installers under src-tauri/target/release/bundle
```

The daemon URL defaults to `http://127.0.0.1:7676` and is editable in the
settings dialog (the gear in the header, or `⌘,`). The **Send app diagnostics
to the daemon** switch is on by default and controls OTLP logs and metrics.
Both settings are persisted to
`localStorage` under `ariadne.settings`. **Display** in the same dialog picks the
theme, which lives under `ariadne.theme`, and the host that the screens show.
Changing the URL clears the query cache and reconnects the event stream.
Settings shows the configured address and live stream state together.
Saving the address starts a connection attempt; it does not confirm a connection.
Expand Daemon setup help for startup and TCP listener instructions.
Use Retry connection after checking the setup. The other settings apply immediately.

In the desktop app, **Terminal** picks where **Open console** runs. Automatic
lets the system pick. The list has the known terminals installed on this
machine, and **Custom command** takes any other one: a program and its
arguments, with `{command}` where the attach command goes, such as
`wezterm start -- {command}`. No shell reads the line. The choice is kept on
this machine, in `terminal.json` in the app's configuration directory.

That daemon is `local`. The app also reads every host its `GET /v1/hosts`
lists: the `[hosts.<name>]` tables of its `config.toml`. The Hosts screen
(`#/hosts`) lists each host's name, kind, status, endpoint and error, as
`ariadne host ls` does, and each named host's sync state line. "Sync now" on a
named host's row asks the daemon for a full sync; it is disabled, with the
reason, while the host is not `ready`. "View logs" on a row opens the daemon
logs drawer on that host. A named host is reached at its endpoint when that is
`http://` or `https://` and the host is `ready`; the app opens one event
stream per reachable host. **Host**, under **Display** in Settings, picks All,
`local` or one named host, and is kept under `ariadne.settings`. Its drop down shows
one state line per host, such as `In sync · 2 min ago` or `Sync failed · 3
problems · next retry in 40 s`, each with its own icon and colour. A failed
host opens its sync problems in place: failures, warnings, missing
repositories, skipped agents and skipped permissions, each failure and warning
with a copy control. The trigger counts the hosts with failures in red, else
the hosts with warnings or pending work in amber. The footer link "Manage
hosts" opens the Hosts screen, where a host is managed. The goals board, the
goal panel, the New dialog, the task panel, the sessions screen, the session
panel and its console, the Needs attention list and the command palette read
and write on the host each item belongs to. The agents screen (one tab per agent
over every picked host; its flags, ranks and switches are written to `local`) and
the Forge tabs (a pull request opens on its
row's host; Start review and Start babysit pick among the hosts with the
repository) read the picked hosts too. The skills, workflows, permissions,
repositories and AI Gateways screens read and write `local`, and say so. They show no host sync
state: the hosts drop down is the one place for sync problems. The AI tab also shows each host's own
device and install. The daemon logs drawer has a
host select of its own, defaulting to the pick. The dashboards screen follows the pick alone. A goal lives on one host: the
New dialog names it, and the goal's orchestrator runs there. A change of host keeps the picked repositories, and the dialog
creates nothing while the host has no checkout of one of them.

## Starting work

Press `N` on any screen to open the New dialog. **New** on the goals board and
the command palette open it too.

1. Pick Session, Task or Goal at the top.
2. Write what you want in the description. Ariadne names the work from it.
3. Check the settings under the description.
4. Press `⌘Enter`.

- A **session** is one agent in one repository, with no workflow. Its console
  opens when the agent is up.
- A **task** runs one agent, or one agent for each column of the workflow you
  pick. Its panel opens.
- A **goal** starts an orchestrator, which plans the tasks with you. Its console
  opens when the orchestrator is up.

A goal and a task also have the field `Base branch`. Name there the branch that
the work starts from and lands on. Leave it empty to use the base branch of the
repository, which the field shows. The dialog does not save this field.

If the agent does not start in one minute, the app shows the task or the goal
with its reason.

The dialog opens on the choices of your last session, task or goal, each on its
own. The app saves them after each successful create and keeps them on this
machine. With complete choices, a description and `⌘Enter` are enough. A choice
that is no longer available is empty, or goes back to its default. A host picked
in Settings wins over the saved host. A change of kind keeps your description
and the settings that you changed.

## Connection status

The sidebar's last child carries the connection state, and it has exactly one
source: the event stream. Green while it is open and the daemon is beating,
amber while the first connection is being made, red once it is gone — which is
the same thing as the screens no longer being live. Hover it for the URL, the
daemon version and its uptime, both of which come from the `heartbeat` the
stream carries; clicking it opens the daemon-logs drawer. Nothing polls: an
idle window makes no requests at all.

## Security

The packaged webview has a content security policy. It loads scripts, styles,
fonts and images from the app, and it permits HTTP, HTTPS, WebSocket and secure
WebSocket connections because the daemon URL is configurable. It permits Tauri
IPC through `ipc:` and `http://ipc.localhost`, so bundled plugins work. It
permits a frame from the app itself, which is what lets the Dashboards screen's
dashboard open in its iframe. It rejects evaluated script, plugins, document
base changes and embedded ancestors.

Links to `http:`, `https:` and `mailto:` destinations open in the system
browser directly, with no confirmation, including Markdown and OSC 8 links in
a session console. Other link schemes do not open. A pull request reference
shows as a pull request icon and `#number`; hovering it shows the repository
and the full URL.

### Scripts

| Script | What it does |
|---|---|
| `npm run dev` | Vite dev server on port 1420 (fixed — `tauri dev` points at it); proxies `/dashboard/` to `dashboard/`'s own dev server on port 1421 |
| `npm run build` | typecheck + production bundle into `dist/`, then `dashboard/`'s own build into `dist/dashboard/` |
| `npm run typecheck` | `tsc -b`, no emit |
| `npm run test` | Vitest, once (`test:watch` to keep it running) |
| `npm run test:browser` | the browser tests, in headless Chromium and WebKit (see `AGENTS.md`, "Browser tests") |
| `npm run lint` | Biome lint + format check |
| `npm run lint:fix` | Biome, applying safe fixes |
| `npm run format` | Biome formatter only |
| `npm run check:unused` | fails on unused declared dependencies, production exports, or non-test source files |
| `npm run gen:api` | regenerate the API types (see below) |
| `npm run tauri <cmd>` | the Tauri CLI (`dev`, `build`, `info`, …) |

Regenerating the API types after a daemon change is covered in
[`AGENTS.md`](AGENTS.md#regenerating-the-api-types).

## Keyboard

| Chord | What it does |
|---|---|
| `⌘K` / `Ctrl+K` | the command palette |
| `⌘,` / `Ctrl+,` | settings |
| `N` | new session, task or goal, from any screen |
| `⌘1` / `Ctrl+1` | Session, in the New dialog |
| `⌘2` / `Ctrl+2` | Task, in the New dialog |
| `⌘3` / `Ctrl+3` | Goal, in the New dialog |
| `⌘Enter` / `Ctrl+Enter` | creates, or saves the open form |
| `[` | fold the sidebar down to an icon rail, and back |
| `G` then `G`/`S`/`K`/`A`/`H`/`R` | goals, sessions, skills, agents, hosts, repositories |
| `?` | the cheat sheet: this table, in the app |
| `Escape` | closes the palette, then the topmost panel |
| `⌘Esc` / `Ctrl+Esc` | leaves a focused console for the pane or the modal around it |
| `?` in a console | the console's keys, by zone |

In a session's console, Enter sends and Shift+Enter adds a line; the composer
grows to six lines and then scrolls. Enter during a turn queues the message.
`⌘Enter` / `Ctrl+Enter` sends it now. The send button opens the same
choices during a turn: **Queue**, then **Steer** or **Interrupt and send**, as
your agent does, and **Stop the turn**. Escape cancels a
running turn, and `⌘Esc` leaves the console. Up, Down and the number keys pick an option of the pending
permission that waits first, from an empty input, and Enter answers it. The plus menu beside the composer holds
Attach image, the mode, the model and the other options of the agent, and its
slash commands, with a search over them all. It also offers Switch agent/model, Resume once the session
has ended, and Copy loaded transcript, which copies the prompt and the answer
of each turn the console has loaded. A command from the menu
or the suggestion list goes into the composer for you to edit; it is not sent.
A message the daemon refuses stays in the console with Retry and Edit. A
console keeps each session's draft, scroll place and open turns while you expand it,
collapse it or change tabs, until the app restarts.

The console has the layout of the terminal console: the transcript, the strip
of subagent links, the plan line, the input and two status rows, and only the
transcript scrolls. A turn starts with a divider, then your prompt, and the
agent's messages and questions with each run of steps between them as one
handle. Click a handle to read the steps of the run, and a step to read its
detail under its row. A pending permission shows its options under its call,
and a click on an option answers it. A question shows its form in its
message. A link of the strip opens a subagent as a tab, and Escape goes back
to main. Ctrl-O has no action in this console.

The console has the two zones of the terminal console: the input and the
transcript. Escape from an idle, empty input gives the keys to the
transcript, and Escape or a typed letter gives them back. In the transcript a
cursor moves through the prompts, messages, questions, runs and steps, and
each item it lands on shows in view. `?` in the transcript or in an empty
input, or a click on `? keys` at the right of status row 1, lists every key.
The cheat sheet that `?` opens outside a console lists the same keys after
the chords above, under one heading for each zone:

| Zone | Keys | What they do |
|---|---|---|
| Input | `Enter` | send the prompt |
| Input | `Shift+Enter` | add a line |
| Input | `⌘Enter` | send now: steer or interrupt; from an empty box, the first queued |
| Input | `↑ ↓` | box rows, then prompt history; the draft comes back |
| Input | `Esc` | cancel the running turn; idle and empty, go to the transcript |
| Input | `/` | open the slash commands |
| Input | `↑ ↓ Enter` | pick and complete a slash command |
| Input | `End` | in an empty box, follow the newest output |
| Queue | `Tab` | reach a queued message and its buttons |
| Queue | `Enter` | take the message back to edit it |
| Queue | `Delete` | remove the message |
| Queue | `Alt+↑ ↓` | move the message |
| Queue | `⌘Enter` | send the message now |
| Permission | `↑ ↓` | pick an option, from an empty box |
| Permission | `1-9` | pick the option of that number |
| Permission | `Enter` | answer with the picked option |
| Permission | `click` | answer with that option |
| Question | `↑ ↓ 1-9` | pick a choice |
| Question | `Space` | check a multi-select choice |
| Question | `Enter` | answer and advance |
| Question | `click` | pick a choice |
| Transcript | `↑ ↓ j k` | select messages, questions, runs, steps |
| Transcript | `Enter →` | open the item in place |
| Transcript | `←` | close the item, or go to its run |
| Transcript | `r` | show the raw input and output of a call |
| Transcript | `y` | copy the item |
| Transcript | `Home End` | go to the first or the newest item; End follows |
| Transcript | `Esc` | give the keys back to the input |
| Transcript | `a letter` | give the keys back to the input and type it |
| Prompts | `Alt+PgUp` | the previous prompt |
| Prompts | `Alt+PgDn` | the next prompt |
| Tabs | `Enter` | on a subagent row, open its tab |
| Tabs | `Esc` | in a subagent tab, back to main |
| Everywhere | `PgUp PgDn` | scroll the transcript by one view height |
| Everywhere | `Tab` | the browser's focus order, never trapped |
| Everywhere | `⌘Esc` | leave the console for the pane around it |
| Everywhere | `Ctrl+F` | find text in the console |
| Everywhere | `Ctrl+G` | pick the mode and the options |
| Everywhere | `?` | open this list, from the transcript or an empty box |

The arrows beside Find
go to the previous and the next prompt. On a wide pane an edit shows its old
and new lines side by side; a narrow pane shows the diff in one column. A
click on an image opens it at full size, and Escape closes it. Neither moves
your place in the transcript.

The two ⌘ chords answer to **either** modifier, on every platform: the app runs
in a Tauri WebView and in a browser tab, and a chord that silently does nothing
because the platform was sniffed wrong is worse than one that answers to both.
Only a printed hint, such as a row of the keyboard shortcuts sheet, picks a side
(`shortcutLabel` in `src/lib/shortcuts.ts`).

See [`AGENTS.md`](AGENTS.md#keyboard) for how chords are bound and guarded, and
for the command palette.

### Keep the overview available

Details open as an overlay by default. On windows at least 72rem wide,
select **Pin inspector** to keep the overview available beside the details.
The inspector reserves space and removes its scrim. Resize its left edge
with the pointer or arrow keys. The split leaves room for the overview.

Escape inside the inspector closes it.
Escape inside a console keeps its existing console action. Confirmation
dialogs remain modal and receive Escape first.

Select **Unpin inspector** to restore the overlay. Expansion also uses the
overlay. Narrow windows use the overlay automatically. Collapsing or widening
restores your pin choice. These mode changes preserve the current selection,
history, console draft, and transcript position.

The pin stays after you close the inspector, also after an app restart. The
next inspector opens pinned until you select **Unpin inspector**.

A pinned inspector stays open when you select another screen in the sidebar.
On Sessions, it does not filter the list.
See [`desktop-app`](../openspec/specs/desktop-app/spec.md) for the layout rules.

## Find text in a console

Select **Find in transcript** to search the current view's loaded text.
Ctrl+F or Cmd+F opens find when a console control has focus.
Text fields, the composer, editors, and nested dialogs keep their shortcuts.
Use Previous and Next, or Enter and Shift+Enter in the search field, to select a match.
The result pane marks the occurrence and shows its block, including folded tool input, output, and diffs.
The console keeps its reading position and draft. Escape or Close find returns focus to the original control.
Search does not change sessions or child views.

The coverage message states when older history remains unloaded.
Select **Load earlier history** to fetch one existing history page and update the count.
New stream text updates counts without moving focus or changing an available selected occurrence.
