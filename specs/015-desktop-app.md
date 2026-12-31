---
id: desktop-app
status: current
updated: 2026-12-31
areas: [ui]
commits: [f37dfd7b, 31bb7611, 10908591, b150ce44, 03f9c8b7, 29e6d84e, 1b09ac10, 66240a5a]
tests:
  - ui/src/components/host-icon.browser.test.tsx
  - ui/src/components/app-shell.browser.test.tsx
  - ui/src/components/release-updates.test.tsx
  - ui/src/components/terminal-settings.test.tsx
  - ui/src/features/**/*.test.tsx
  - ui/src/features/**/*.browser.test.tsx
  - ui/src/features/**/*.test.ts
  - ui/src/routes/**/*.test.tsx
  - ui/src/routes/**/*.test.ts
  - ui/src/api/**/*.test.ts
  - ui/src/api/**/*.test.tsx
  - ui/src/events/**/*.test.ts
  - ui/src/events/**/*.test.tsx
  - ui/src/components/**/*.test.tsx
  - ui/src/hooks/**/*.test.tsx
  - ui/src/lib/**/*.test.ts
  - ui/src/lib/tauri-config.test.ts
  - ui/src/telemetry/provider.test.tsx
  - ui/src/telemetry/telemetry.test.ts
  - ui/dashboard/src/**/*.test.ts
  - ui/dashboard/src/**/*.test.tsx
  - ui/dashboard/scripts/**/*.test.mjs
---

# Desktop app

Ariadne Desktop: the same daemon, driven from a window. A Tauri shell around
a React app that talks to the daemon over HTTP and follows one SSE stream. It
reaches only a loopback TCP listener: the Tauri origins and Vite origins are
allowed by default, and another browser origin needs `tcp_allowed_origins`
under 012.

## Scope

In: the app's layout and screens, how it reaches the daemon, the query-key
and event-stream conventions, the routes and keyboard chords, and parity with
the CLI.

Out: the daemon endpoints themselves (012).

## Behavior

1. Every user-facing action exists here and in the CLI alike (014). A feature
   that lands in one is not finished until it is in the other.
2. The shell has a sidebar ending in daemon connection status and one 3rem
   header with the screen's name as its only `h1`. The current screen supplies
   its filters, view controls, pickers and actions to that header. The header
   measures the control widths and the space available after the fixed actions.
   It shows all controls inline if they fit. Otherwise it reserves room for one
   Filters button and puts the controls that do not fit, in order, in its popover.
   The button counts folded filters set to a value other than their default.
   A control does not move while its own popup is open. Below 72rem, the fixed
   controls (goals status tabs and attention) show icons without labels.
   Below 48rem, the gaps are tighter and the counts are badges on the icons.
   The title is never cut from 36rem up, the narrowest header.
   Primary buttons such as New and Add machine stay inline. The header stays
   one row high at every window width, including with a pinned inspector.
   Rule 149 states the tabs, the count and the actions that a screen adds.
   Each control keeps its accessible name, behavior, URL state and loading
   Skeleton where it has one. Without the shell, screens render controls in place.
   - A control has no label beside it. A select names what it holds in its own
     text, such as All ranks, and a toggle is one button with its text inside.
   - Goals shows Group, Tree and the task count in the header.
   - Sessions shows search, Agent, Status, Seat, Directory, Activity, scope
     chips, Clear filters and the count in the header.
   - Both Forge tabs show search and the repository filter in the header.
     Pull requests also shows Whose requests, and Issues shows Assigned to me.
   - Agents shows Add agent, Refresh and the current tab's model filters in
     the header. Its model table keeps bulk actions in the body.
   - Permissions shows the repository filter in the header while Learned is open.
   - Skills and Workflows show their document pickers and their editing
     actions in the header.

   Goal, task, session, and pull request (026) details
   occupy one pane that floats over the screen at its right edge. The URL
   selects its contents. The screen keeps its full width and layout behind
   the pane, under a scrim that uses the dialog's own `SCRIM` token. A click
   on the scrim closes the pane, the same as the close button, and Tab stays
   inside the pane while it is open. The pane slides in from the right and
   the scrim fades in, unless the system asks for reduced motion. The close
   button is the last control of the pane's header, in view and in tab order
   (rule 149). The pane opens on the first control of its panel, not on a
   control of the frame. A toggle beside the close button expands the pane to near-fullscreen, centered, the same size as the
   console's own expanded modal; a second press collapses it back to its
   docked width, and the resize handle hides while it is expanded. Each open
   starts docked — nothing remembers the expanded choice. The left handle
   resizes the docked pane by pointer or keyboard between 24rem and 60% of
   the window. A drag saves the width once, on release, and a double-click
   resets it to the 36rem default; settings preserve the choice.
   Below `md`, the pane covers the screen at full width. The pane holds one
   panel at a time: a task opened from a goal replaces the goal's panel
   rather than stacking on it, carrying a breadcrumb back that reopens the
   goal in its place. Session drill-downs use that pane too. Escape inside
   it, or its own close control, closes the pane outright — never back to a
   goal a task replaced, even from a URL that names both. Closing preserves
   the existing history and, where an opener is still on the screen, focus
   return. Replacing a panel keeps focus inside the new pane. An old panel
   gives the first opener to its replacement. Closing the final pane returns
   focus to that opener if it remains mounted.
   If a focused control disappears, focus returns to the pane itself unless
   another control already has focus. This includes controls inside the pane's
   modal portals: cancelling a goal or task, retrying a task, and collapsing
   the expanded console or diff. Open dialogs retain their own focus.
   The header does not shrink, and the body scrolls within the
   remaining height, with one full-height child for the session view.
   In the shell, **Pin inspector** appears from a window width of 72rem.
   Its icon is a pin while unpinned and an unpin icon while pinned.
   Pinning reserves the inspector width beside the overview, without a scrim
   or Tab trap. The inspector remains a named nonmodal region. Nested dialogs
   retain their modal semantics, focus handling and Escape ownership.
   Pinned resizing leaves at least 48rem for the sidebar and overview.
   Unpinning, expansion, or a window narrower than 72rem restores the overlay.
   Collapsing or widening restores the explicit pin choice.
   Mode changes keep the same content mounted, without URL or history writes,
   preserving drafts, transcript position and the original focus-return target.
   The pin is a lasting preference of the reader. It stays when one panel
   replaces another in the open pane: a task replaces its goal, the breadcrumb
   brings the goal back, or one row replaces another. A close keeps the pin,
   and so does an app restart: it is held in `localStorage`. The next pane
   opens pinned from a window width of 72rem. Only **Unpin inspector** clears
   the pin. The next pane then opens as an overlay. A pane that opens in a
   narrower window with the pin on keeps its opener as the focus-return target.
   A pinned pane follows the left sidebar. A sidebar entry opens its screen
   with the same panel open and pinned. The link takes the panel's own params:
   `?pr=`, `?task=`, `?goal=` or `?session=`, with `?tab=`, `?session=` and
   `?host=`. It takes no filter of the screen it leaves. A panel of the same
   entity stays mounted, with its drafts, transcript position and focus-return
   target. A Forge tab takes a pinned panel along in the same way. An unpinned
   pane does not follow: the sidebar link opens the bare screen. With no pane
   open, a sidebar link or a Forge tab also opens the bare screen.
   A pinned goal panel stays open on every screen. Unpinning it there leaves
   it on that screen as an overlay. An unpinned `?goal=` link from another
   screen still goes to the goals board. With the pin on, such a link also
   goes to the board, unless a goal pane is open. This includes a link beside
   a pinned task or session pane, and the breadcrumb of such a task pane.
   On the sessions screen, `?panel_goal=` and `?panel_task=` name a carried
   goal or task panel. They filter nothing. `?goal=` and `?task=` stay the
   list's filters. A session picked from the list replaces the carried panel.
   A task picked inside a carried goal panel opens on the goals board and
   takes that panel's history entry. The command palette acts on a carried
   panel's goal or task.
   Close closes a pinned pane outright. A sidebar link or a row beside the
   pinned pane can push an entry over it. Close rewrites such an entry and
   does not step back to the earlier panel. That entry still closes in place
   after the pin is off.
   On Linux (WebKitGTK) every scroll area gets a thin scrollbar in theme
   colours, light and dark, from one rule in `index.css` keyed on a
   `data-platform="linux"` marker; macOS keeps its overlay scrollbars.
3. Screens: the goals board (one list of task rows) has Active,
   All and Finished status tabs (rule 110). A status-menu icon holds a custom
   selection. The rows of one goal are adjacent, and the goal line over them
   carries the goal's tokens in the token column (rule 39). The task
   panel (facts, diff, history), sessions — Ariadne's own,
   each shown in its console — skills, repositories, the agents of
   the daemon's ACP registry with their launch flags and the models each may
   be staffed on, Workflows — shipped and user workflows grouped separately,
   with a document editor and a parsed preview drawn as a numbered pipeline
   — Permissions — the AI permission model's settings behind the `ai`
   permission mode (022) — Dashboards
   (rule 37), and a daemon-logs drawer. The Skills and Workflows screens each
   put a filterable combobox in the header: its
   trigger reads as the selected row or a placeholder, its popup groups
   "Shipped with Ariadne" apart from "Yours", a row shows its name and (a
   workflow's step titles joined by " · ", or a skill's summary line) under
   it, and typing narrows by either. Picking a row, with the keyboard or the
   pointer alike, puts its name in the URL and opens its editor below the
   combobox, full width; the unsaved-changes guard runs on a pick exactly as
   it runs on any other navigation away from a dirty draft. Neither screen
   shows a list panel at any width. `workflows-page.test.tsx`,
   `workflow-editor.test.tsx`, and `workflow-preview.test.tsx` prove the
   workflow screen rules. The editor and preview share the screen in equal
   columns, and a parser refusal marks its source line in the editor
   (`workflow-editor.test.tsx::puts the editor and preview in equal
   columns`, `workflow-editor.test.tsx::parses each draft once for the
   editor and preview`, `workflow-editor.test.tsx::marks the line the parser
   refuses in the editor`, and `workflow-language.test.ts::classifies
   workflow names, columns, metadata, and descriptions`). The editor also
   completes and explains the document as it is typed. It reads the whole
   document, as the parser does: it finds the `workflow` header after leading
   blank lines, offers and explains nothing on or before it, and matches keys
   with case. At the start of a column's body line it offers `skills:`,
   `ranks:`, `session:` and `gate:`, except a key the column already has,
   `ranks:` in a column with `session:`, `session:` in a column with
   `ranks:`, and `session:` where no earlier column can be named. It offers
   no value on a line of a key it would not offer. After `ranks:`, or after a comma in its
   capability band, it offers each eligible `fast`, `balanced`, `frontier`, `flagship` or
   `local` rank that the line does not already name. A capability band has no
   preference order. After `gate:` it offers `committed`, `pushed`, `merged`
   and `request-merged`. After `session:` it offers the id of each earlier
   column that has a kebab-case id, once, and no `session:` of its own, with
   the column title as the detail, and never the column's own id, a later column, or a column with
   `session:`. After `skills:`, or after a comma in its list, it
   offers the skill catalog's names with each one's summary as the detail,
   leaving out `orchestration`, `pr-reviewer`, `explainer` and a skill named anywhere else
   on the same line, on either side of the cursor. Hovering a key, or a rank
   or gate value, shows one sentence on what it means, right up to the
   character before the value starts even with no space after the colon;
   the sentence of `session:` says that the column runs in the session of the
   named column. Hovering a skill name shows its summary, or that the catalog
   has none by that name
   (`workflow-help.test.ts::offers the body keys at the start of a body
   line`, `::finds the workflow header after leading blank lines`, `::matches
   keys with case`, `::offers no key the column already has`, `::keeps ranks
   and session apart`, `::counts keys of the current column alone`,
   `::offers earlier columns without a session after session:`, `::offers no
   session value in the first column`, `::offers no session: key where no
   earlier column can be named`, `::offers only kebab-case, distinct earlier
   column ids after session:`, `::offers no value after ranks: in a column
   with session:, or after session: in one with ranks:`, `::offers no value
   on a line whose key the column already has`, `::says a session column runs in the
   session of the named column`, `::shows nothing on a header that follows
   blank lines`, `::offers the rank words after ranks:`, `::offers rank words
   after a comma, excluding the one the line already names`, `::excludes a
   rank already named later on the line, inserting before it`, `::ends a rank
   completion at the end of the token the cursor sits inside, in the first
   segment`, `::ends a rank completion at the end of the token the cursor
   sits inside, in a middle segment`, `::ends a rank completion at the end
   of the token the cursor sits inside, in the last segment`, `::offers the
   gate words after gate:`, `::offers skill names after skills:, with each
   summary as the detail`, `::never offers orchestration, pr-reviewer or explainer`,
   `::offers skill names after a comma, excluding the one the line already
   names`, `::excludes a skill already named later on the line, inserting
   before it`, `::excludes skills named on both sides, inserting between
   them`, `::explains the skills key`, `::explains the ranks key`,
   `::explains the gate key`, `::explains the rank value frontier`,
   `::explains the rank value balanced`, `::explains the rank value fast`,
   `::explains the rank value local`, `::explains a rank value named among
   others on the same ranks: line`, `::explains the gate value committed`,
   `::explains the gate value pushed`, `::explains the gate value merged`,
   `::explains the gate value request-merged`, `::explains a rank value
   directly after the colon, with no space`, `::explains a gate value
   directly after the colon, with no space`, `::explains a skill name
   directly after the colon, with no space`, `::shows a known skill's
   summary`, `::says when the catalog has no such skill`). The preview draws
   each column as a numbered step on a vertical rail, a card holding its
   title, id, description, skills and every eligible rank in its capability
   band in that order, and ends the rail with a marker for the end of the
   task; a step's gate shows as a labelled chip on the connector below it,
   and a step with no gate leaves that connector bare
   (`workflow-preview.test.tsx::draws the steps as a numbered pipeline, in
   order, ending with a marker`, `::shows a card's title, id, description,
   skills and rank, in that order`, `::shows every rank of a step's
   capability band as its own badge`, `::shows a step's gate as a chip on
   its connector, and none where a step has no gate`, and `::shows a parser
   refusal at its line, and dims the last good preview`). `skills-page.test.tsx` proves the
   combobox rules the skills screen shares with it. The New workflow dialog
   gives its document the same editor and a live preview beside it, two
   columns wide: a parser refusal marks its line in the editor the same way,
   and the editor offers the same skill autocomplete and hover help. Its
   document opens on the template named after the name field and keeps
   following it there until the document itself is edited, after which the
   name no longer rewrites it; the dialog's own dirty-close guard answers to
   either field (`create-workflow-dialog.test.tsx::puts the editor and the
   preview in two columns`, `::sends the live document to the parser, and
   redraws the preview from its answer`, `::marks a parse error on its line
   in the editor, and shows it in the preview`, `::completes a skill name
   from the catalog after skills: in the dialog editor`, `::explains a
   skill named on a skills: line, through the dialog editor's hover help`,
   `::opens on the template named after the placeholder`, `::follows the
   name until the document is touched, so nobody types it twice`, `::stops
   following the name once the document itself is edited`, and `::asks
   before dropping a document edited by
   hand`).
4. Types are generated from the daemon's OpenAPI document, so a DTO change
   that is not reflected here fails the typecheck rather than the app.
5. One SSE connection serves the whole app, with a dispatcher and reconnect
   machinery behind it; fat events (012) are applied to the cached queries
   directly rather than triggering a re-fetch.
6. The app exports its own logs and metrics to the selected daemon's OTLP HTTP
   routes. The resource names service `ariadne-desktop` and the app version.
   Settings keeps **Send app diagnostics to the daemon** on by default; off
   sends no app diagnostics. API duration uses the method and route template,
   never request paths or bodies. It also counts stream reconnects and route
   navigations. Console warnings, errors, browser errors, and unhandled
   rejections become log records without request or response bodies.
   Native shell log events at the shell's configured level also reach the
   desktop resource when diagnostics are on. Their target is `tauri`.
   Development event payload debug lines are outside telemetry.
7. Query keys follow one convention, so an event knows which caches it
   invalidates.
7. The Tauri shell holds only four commands, `release_update`, `open_console`,
   `terminal_settings` and `set_terminal`, and `ui/src-tauri` is excluded from
   the cargo workspace, so a workspace build never builds the app. The first
   two find the CLI that the installer recorded (`cli.rs`).
   `open_console(id, host)` opens a terminal on this machine that runs
   `<cli> attach <id>`, with `--host <host>` when `host` is set (`null` is the
   local host). It refuses an empty `id` or `host`, or one with a character
   outside `A-Z`, `a-z`, `0-9`, `.`, `_` and `-`, and the error names the bad
   argument. An `id` can also have `~`, because the session of a far task has
   the id `far~TASK~SESSION` (037, rule 105). It passes each argument as one process argument and never builds a
   shell string; on macOS the arguments reach AppleScript as `argv`. The
   user picks the terminal in Settings (rule 7a). With the default,
   Automatic, the OS picks it: macOS runs, through `osascript`,
   Ghostty when it is the default app for `.command` files, then
   Terminal.app, which is also the choice when any other app is the default;
   Linux tries `$TERMINAL`, `x-terminal-emulator`,
   gnome-terminal, konsole, kitty, alacritty, then xterm; Windows tries `wt`,
   then `cmd /c start`. The choice is a pure function of the OS, the
   environment, that default app and a probe for each binary. A terminal counts as started
   when it has exited with success or is still running after 300 ms; one that
   exits with a failure in that time (no display, or `osascript` cannot reach
   the terminal) hands over to the next. The command returns at that point at the
   latest, and never waits for the terminal to close. When none starts, it
   returns an error that names the terminals it tried, including `Terminal.app`
   on macOS. On Windows the arguments are never joined into a `cmd`
   string. `wt` gets each argument apart, with `;` escaped as `\;` so that a
   CLI path with a semicolon stays one argument. `cmd /c start "" ariadne
   attach <id>` starts in the CLI's directory and names only the file, so
   `&`, `^`, `%` and `;` in the directory are never parsed by `cmd`. The capabilities file
   grants it nothing extra, and the shell has no shell plugin.
   7a. Settings has a Terminal field, in the desktop app only. It offers
   Automatic, each known terminal installed on this machine, and Custom
   command. macOS knows Terminal.app, Ghostty, iTerm2, kitty, Alacritty and
   WezTerm; Linux knows Ghostty, GNOME Terminal, Konsole, kitty, Alacritty,
   WezTerm and xterm; Windows knows Windows Terminal, Command Prompt,
   Alacritty and WezTerm. Automatic or a known terminal is saved when picked,
   and a custom command on Enter or its Save command button. A custom command
   is a program, by name or full path, and arguments. Exactly one argument is
   `{command}`, which becomes the separate arguments of the attach command.
   Quotes group a word and a backslash escapes a character (not on Windows);
   no shell reads the line. The native side validates the choice and keeps it
   in `terminal.json` in the app's configuration directory of this machine,
   never in the daemon. `open_console` reads it there and takes no program
   from its caller. A picked terminal that is gone or does not start is an
   error that names it, and no other terminal opens. A picked terminal that is
   gone stays in the list, marked "not installed". A file that cannot be read,
   or whose choice is not valid on this OS, is an error in Settings and on
   "Open console" until a new choice is saved. Settings then selects no
   terminal, so each choice, Automatic included, can be saved. Settings looks
   for the installed terminals again each time it opens.
8. On Linux, the shell sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` before the
   webview starts, unless the user already set it. WebKitGTK's DMA-BUF
   renderer aborts with `EGL_BAD_PARAMETER` on some systems; this stops that
   abort. macOS is unaffected.
   On macOS, the shell disables WKWebView's automatic quote and dash
   substitution before the webview starts, so code and structured data stay
   unchanged. WebKitGTK does not compile automatic text replacement, so Linux
   has no equivalent setting.
9. On Linux the shell also tells GTK its own application id (`enableGTKAppId`,
   so the identifier `dev.ariadne.ui` becomes the window's), which is how a
   desktop shell matches the window on screen to the entry the installer
   wrote for it (016) — and therefore how the window gets the app's icon
   rather than a generic one.
10. On macOS, the window accepts the first mouse click, so a click on an
    inactive window also operates the control under the pointer.
11. The primary surface is the macOS Tauri window (WebKit): a layout change is
    verified there, not only in a browser.
12. The app is checked by `npm test`, `npm run typecheck`, `npm run lint` and
    `npm run check:unused` before a commit.
13. A goal, and on a task of a goal a workflow runs each column's staffing
    row, each name a concrete `<agent>:<model>` before their form can submit,
    where `<agent>` is a registry agent id (011), and an empty effort stays
    valid and uses that model's default effort.
14. The model picker is one popover of three columns: agent, model and
    effort. A search box and a "Show disabled" switch sit above them (011).
    The agent column lists each agent that has a shown model. Each row has
    the agent's icon and id, in the order the catalog first names the agent.
    A pick there fills the model column with the models of that agent. Each
    row has the model id and its description. A pick there fills the effort
    column with `auto (<default>)` and the model's efforts, with their
    descriptions. A pick there completes the choice and closes the popover.
    The popover opens on the current pin, with its agent, model and effort
    selected. The trigger shows the agent icon, the model and the effort. It
    shows "Choose a model" when no model is chosen. A non-empty search
    replaces the agent and model columns with one list of the matching
    models. Each row has the agent icon, the model id and its description.
    A pick there clears the search and shows the columns on that agent and
    model. The picker takes no free-text model. A saved pin that is not in
    the catalog still shows on the trigger as it is. The arrow keys move
    within and across the columns, and Enter picks. Escape closes the
    popover and not the form dialog around it. No screen shows an automatic
    or default model; `auto` is an effort choice only.
    A form that offers a host list gives the picker a host column to the
    left of the agent column; the form passes the list only while a named host
    is listed. Each row has the host's icon (rule 82), and its name and
    load in the format of rule 119. A host
    the app cannot reach is a disabled row with its reason. A host pick fills
    the agent and model columns with the models of that host and yields the
    host with an empty model and effort. The search finds models only within
    the selected host. The trigger shows the host icon and name before the
    agent icon. With no host list, the picker has no host column and the
    trigger shows no host. Tests in `ui/src/features/models/pin-picker-hosts.test.tsx`:
    “shows a host column left of the agents, and the host on the trigger,
    while hosts are listed”, “disables a host the app cannot reach and shows
    its reason”, “fills the agent and model columns with the models of the
    picked host, and yields the host”, “searches only the models of the
    selected host”, “shows no host column and no host on the trigger without a
    host list”.
15. The client checks only the shape of a pin: one `:`, with text on both
    sides of it. Which agents exist is the daemon's answer, so the client
    refuses no agent id by name. Only the first `:` splits the pin; a later
    one is part of the model.
16. A model the catalog lists takes only the efforts the catalog gives it. A
    model the catalog does not list takes a free-text effort, as the daemon
    takes any effort that is not blank for such a model (011).
17. The task form's skill boxes suggest only skills that can staff a task
    agent; the orchestrator's own playbook is not among them, for any
    column's agent. The skills screen marks that playbook beside its built-in
    mark, staying editable and resettable like any other shipped skill.
18. The agent activity feed shows each event by its kind in plain words: Tool
    call, Tool result, Permission asked, Permission answered, Agent said, and
    so on for every kind the daemon records; an unknown kind shows its raw name.
    A colored dot from the status ramp — warn for permission events, danger for
    errors, active for agent messages, pending for tool calls — precedes the
    plain words. The summary is the daemon's one-line gist, or derived from the
    payload when empty: the tool name and its first argument, showing `Read
    /tmp/x.png` or `Bash git status`. Consecutive rows of the same kind and the
    same tool and child fold into one, such as `Tool call · Read /file ×7`,
    which expands to the individual rows. A child's stored event prefixes its
    kind with the child's title (or id), such as `readiness_review · Tool call
    · Bash cargo test`; it never folds with a parent or another child. Its
    first `subagent_update` reads `Subagent started · <title>` and a later
    terminal update reads `Subagent <state> · <title>`, using its id where the
    title is empty. A running child has a pending dot, a completed one active,
    and a failed one danger. Each row still expands to its raw payload.
19. The sessions screen lists the sessions Ariadne has run in one table,
    newest activity first: the title, the status, the work — in one column,
    the seat a session holds as a badge, the goal it is under and the task
    under that, each of which narrows the table to its sessions when picked —
    the agent, the age and the tokens. It reads `GET /v1/sessions` whole,
    ended sessions included, and every row shows its short id and its working
    directory under its title. The header filters narrow the listing by agent
    from `GET /v1/acp-agents`, status, seat, directory, since day and until day.
    The header also has a search over titles and a chip for each `?goal=` and
    `?task=` scope. The search leads the controls and the count comes last.
    Each menu trigger names its filter and selected value and is dashed while
    unset. The directory and the activity window open a
    popover — the window with Today, Last 7 days and Last 30 days one click
    each, and an empty day shown as "Any day" rather than as the date WebKit
    fills an empty date field with. Clear filters drops all the list filters
    and scope chips in one step. Each filter is a
    URL search param (`?agent=`, `?status=`, `?seat=`, `?dir=`, `?since=`,
    `?until=`, `?q=`), so a narrowed screen is what its URL says and opens
    again with those filters set; a typed one narrows the rows once the
    typing has settled rather than on every keystroke, and a day is compared
    as the moment that bounds it — the first instant of the day as `since`,
    its finest last moment as `until` (`23:59:59.999999999Z`), in UTC, so a
    day holds every session active on it. `status`, `seat`, `goal` and `task`
    reach `GET /v1/sessions`; `agent`, `dir`, `since`, `until` and `q` narrow
    its rows here. `status` and `seat` are remembered between visits; the
    rest are not, since they are for finding one session. The count line
    reads `<shown> of <total> sessions`. Picking a row opens its own panel
    (`?session=`). No control on the screen starts a session without a goal
    or a task.
20. The goal, task and session panels, and the session drill-downs inside the
    goal's and the task's own, share one header component: an optional
    breadcrumb row back to the entity this one is drilled into (a goal, for a
    task's or a session's own panel; a task, for one of its sessions), which
    names that ancestor alone, with
    the focus ring every other control in the app wears; the title row, the
    title truncating to one line with the full text as its `title` attribute,
    then the menu of the panel's own actions, Pin, Expand and Close, and no
    other icon (rule 149); and the dense meta row,
    the entity's status badge first, then its id, then when it was made and
    when it last moved. A goal opened straight from the board carries no
    breadcrumb, nor does a session opened on its own. A session drill-down's
    breadcrumb replaces the "Back to …" button it used to be. The loading and
    the error state of a panel render inside its scrolling body, under a
    header that names the entity only where its data already has, so a
    failed refetch of a goal already cached shows that goal, under its one
    title, with one inline notice above it rather than a second title and a
    lost panel. The same holds for every read that has content cached: shared
    tables, the goals board, a goal's task list, and a task panel with its
    history keep showing that content when a refresh fails, under
    one `RefreshWarning` ("Could not refresh …", marked as possibly outdated,
    with a Retry for that read alone). A read that never succeeded shows the
    load error instead. The warning leaves with the next successful refresh;
    actions, confirmations and their error feedback are untouched. The goal, task, session and pull request panels open on a facts block
    above their tabs (rule 151). A stepped task's own workflow section is rule 40's.
21. Every session is shown in its console, which draws the turns of the
    daemon's trajectory (040): rules 89 to 109 say what a turn shows. The
    session view mounts it in the session panel, a task, a goal and a pull
    request, with no switch and no URL parameter. The UI reads a session through
    the trajectory routes alone
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows the turn console in the session view, with no parameter`,
    `ui/src/features/sessions/session-mounts.test.tsx::shows the turn console in the session panel`,
    `::shows the turn console in a task`,
    `::shows the turn console in a goal`,
    `::shows the turn console in a pull request`).
    The daemon folds the events, and the console folds none. A person's prompt
    and a developer prompt (`source: "daemon"`) are Markdown, drawn by
    `components/markdown.tsx` as a message is: `h1` to `h3` in a visible scale
    above body text, lists with their nesting, task-list checkboxes, `del`,
    `kbd` and inline code styled, a single newline in a prompt still a line
    break, and a fenced block a `CodeBlock`
    (`ui/src/features/sessions/console/blocks.test.tsx::renders a prompt as Markdown: headings, task lists, a fenced block, and a single newline still breaks`,
    `::renders a developer prompt as full Markdown under its head row`,
    `::draws <kbd> in a prompt as a kbd element, and leaves other raw HTML as text`,
    `::shows the time of a prompt and marks a queued one`).
22. An input box posts a prompt as `{"text"}` to
    `POST /v1/sessions/{id}/console/input`: Enter sends it, and Shift+Enter
    adds a line. A failed post is kept, rule 22d. The box is disabled while
    the session is not live. While a turn runs, as rule 99b says, the send options (rule 22g) hold Stop, which posts
    `POST /v1/sessions/{id}/console/cancel` with no body, and Escape inside
    the console cancels it too. A pending permission is answered as rule 93
    says
    (`ui/src/features/sessions/console/composer.test.tsx::disables the input and Send while the session is not live`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::cancels a running turn with Stop and with Escape`,
    `ui/src/features/sessions/console/composer.test.tsx::gives the input the keyboard when asked to on arrival`).
22b. The composer (`console/composer.tsx`) starts at one line and grows with
    newlines and pasted text to six lines, then scrolls inside. Send is an icon
    button with a tooltip at its right edge, aligned with its last line and never
    wrapping under it, disabled while the draft is blank with no attachment (rule
    22j) or the session is not live. The composer has two buttons and no other:
    the plus menu (rule 22e) at its left edge, and Send at its right edge.
    While a turn runs, Send opens the send options (rule 22g)
    (`ui/src/features/sessions/console/composer.test.tsx::has the plus menu on the left and Send on the right, and no other button, while %s`). Enter sends and Shift+Enter adds a
    line; an Enter that ends an input-method composition does neither, and a
    pasted text keeps its lines.
22c. Text typed in the composer always posts to the input route (rule 22).
    The composer answers no question: the form in the question's message does (rule 94).
22d. A message the daemon refuses leaves the queue and stays in the
    console with the error, a Retry and an Edit. Retry sends the same
    text again and leaves the draft as it is. Edit takes the text back into the composer in front
    of any newer draft, and gives the composer the keyboard. Refused messages are
    retained with the console's state (rule 99g), so Expand, Collapse and a
    change of tab keep them, and a send that fails after the pane was
    replaced shows in the pane now mounted. A refused message with attachments
    goes back to the composer instead (rule 22m).
22e. A plus menu beside the composer searches, by name and description, these
    entries, in this order: `Attach image` (rule 22l), while the session is
    live; the mode and the options (rule 136); the session actions; and the
    agent's commands (rule 23c). The session actions are Switch agent/model, where
    the session's goal is not cancelled; Resume, only while the session is
    not live; and `Copy loaded transcript (main)`, which copies the prompt and
    the answer of each turn the console has loaded, and nothing older. Switch and Resume are the session actions of
    the session panel (`session-actions.tsx`), with the same dialog, toasts
    and navigation to the successor or the revived session. A command picked
    from the menu goes into the composer for editing in front of any draft,
    with the caret after it, and is never sent. After a pick the composer
    has the keyboard. Every entry is a button, so a click, a tap and the
    keyboard reach it: the search field takes the keyboard on opening, Down
    walks the entries, Up returns to the field and Enter in the field picks
    the first match. A long command name or copy label is cut with an
    ellipsis, whole on hover, and the list never scrolls sideways. The menu has
    no global fold action.
22f. A question the agent asks with its own tool, an ACP form elicitation
    (021), is answered from its form (`console/form-card.tsx`). The console reads
    `GET /v1/sessions/{id}/questions` and draws the form of each open question
    in its transcript message, as rule 94 says.
    The transcript draws every field of the form in spec 040, rule 13.
    It keeps field descriptions, choices and the answer after the console opens again.
    This includes a question in a subagent transcript.
    A host without the form retains the legacy question display.
    The question itself is the message of the transcript (rule 94a), and the form draws no question text.
    The form holds only the choices, the own-answer field, Skip and Dismiss.
    A multi-select step and a typed step also have Next, or Send on the last step.
    Each question occupies one step, in the console body font and size.
    For a form of several questions, the form also shows the position and the short title of the question.
    Large numbered choice rows show titles and descriptions.
    A single choice shows its number as one small muted keycap (`console/choice-key.tsx`)
    in front of its label, in the form and in the choice list of rule 94a.
    The keycap has a fixed width and tabular digits, so all labels start at one column,
    and it aligns to the first line of the label. A multi-select choice keeps its check box.
    (`ui/src/features/sessions/console/choice-key.browser.test.tsx::starts every label of the form at one column and keeps the keycap on the first line`,
    `::starts every label of the choice list at one column and keeps the keycap on the first line`,
    `::reads on a selected choice button in the light theme`,
    `::reads on a selected choice button in the dark theme`).
    A case-insensitive "(Recommended)" title suffix becomes a Recommended badge.
    A recommended choice and a selected choice look different: only a selected choice has the filled style.
    A single pick advances, or sends immediately on the last step.
    Multi-select check rows use Next, or Send on the last step.
    An Other companion is a string field without choices, directly after its choice field,
    named `<choice key>_custom` or `<choice key>_other`.
    Claude emits `question_N` and `question_N_custom`. Antigravity emits `qN` and `qN_other`.
    Codex and OpenCode emit no companion. A choice and its companion form one question.
    The companion appears as "Type your own answer…". Enter confirms typed text.
    A free-text question has one input. Other fields, including numbers, each occupy one step.
    Picks remain in `content[key]`. Typed text remains in the companion key,
    `content[key_custom]` or `content[key_other]`.
    A custom single-select answer without a pick sends only the companion key.
    Skip omits the question and its companion. Dismiss posts `{"action":"decline"}`.
    Accept posts `{"action":"accept","content":{...}}` to
    `POST /v1/sessions/{id}/questions/{question_id}/answer`.
    In the transcript the form does not take focus when it opens, so the input keeps the keys.
    Once it has focus, scoped keys 1–9 select rows, arrows move focus,
    Enter confirms, and Back returns to the previous question. Composer keys remain with the composer.
    A failed post displays its error in the danger colour and allows another attempt.
    A closed form folds to one line per question: "<field title, else message> → <answer>".
    Custom text merges into that question, without raw companion keys.
    Dismissed, withdrawn, cancelled, and session-closed forms show one status line.
    Clicking the summary opens the full form read-only, with picks marked.
    In the transcript, a closed question is the folded row of rule 94a.
    An attention block shows the console's form card for every open question, whatever
    the shape of its form, and answers in place; one single-select question, including
    its companion, answers with one click and displays the Recommended badge. A failed read of the list shows its
    error with Retry, which reads the list again. A read of the list that lands
    after the console moved to another session draws nothing. A session
    that is not live takes no answer. While a question is open the console's
    status row says `waiting for you`, and the session activity feed labels
    its `question` event `Waiting for you`
    (`ui/src/features/sessions/console/form-card.test.tsx::draws one question at a time with large choice rows`,
    `::draws an open question once in the transcript, and holds its form in its message`,
    `::shows the position and the short title of a question in a form of several`,
    `::marks the recommended choice apart from a selected one`,
    `::sends the answers as accept with the content of the form`,
    `::sends decline when the user dismisses the question`,
    `::shows a failed answer on the card and lets the user try again`,
    `::draws no card of the session it left when its question read lands late`,
    `::says the session waits for the user while a question is open`,
    `ui/src/features/sessions/console/form-questions.test.ts::reads each field of the schema with its choices as the agent wrote them`).
22g. During a turn, Enter queues the message (rule 22), and ⌘Enter or
    Ctrl+Enter sends the draft now: the post carries `delivery: "now"`
    (008, rule 12). While a turn runs, the send button is named `Send options`, and a click
    opens a menu that sends nothing by itself. Its items are `Queue`, which
    does what Enter does; the send-now action; and `Stop the turn`. The
    send-now item reads what the session's `send_now` says: `Steer`, or
    `Interrupt and send` for `interrupt`. The agent does one of the two, so
    the menu never shows both. Each item shows its key. After a pick the input
    has the keyboard. An Escape while the menu is open closes it and
    cancels no turn. A menu that is open when the turn ends holds `Send` alone.
    An Escape there gives the keyboard to the send button, or to the input
    where the draft is blank. The send button is one element in both states:
    it keeps the keyboard when a turn starts or ends, and gives it to the
    input where the end of the turn disables it. The menu closes when the session ends, and
    stays closed when the session is live again.
    In a narrow console the input and each control stay inside
    (`ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::keeps the composer's controls inside the console during a turn, at every width`). Between turns the button sends,
    and the chord sends as Enter does. With a blank draft, `Queue` and the send-now
    item are disabled, and the chord sends the first queued message now (rule 22i).
    With no queued message, it sends nothing. While a permission waits, the
    chord does what Enter does. While the suggestion list shows, the chord
    completes the command as Enter does (rule 23c). The Retry of a refused
    message (rule 22d) queues it
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::queues on Enter during a turn, and sends now on %s+Enter`,
    `::opens the send options during a turn, names send now after %s, and sends now on a click`,
    `::queues the draft from the send options`,
    `::offers only Send in open send options once the turn ends`,
    `::cancels no turn on Escape while the send options are open`,
    `::opens no send options of its own when an ended session is live again`,
    `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::gives %s the keyboard on Escape in send options that outlive the turn, %s`,
    `::gives %s the keyboard when the turn ends %s`,
    `::keeps the keyboard on the send button when a turn starts`,
    `::sends from the button between turns with the key '%s', and opens no menu`,
    `::names the send options in a tooltip`,
    `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::gives the input the keyboard after a pick in the send options, and the button on Escape`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows no send options between turns, and Control+Enter then sends as Enter does`,
    `::sends nothing now from an empty draft, and never a queued message again`,
    `::answers a pending permission on Control+Enter as on Enter`,
    `::completes a suggested command on Control+Enter during a turn, as on Enter, and sends nothing`,
    `::queues the Retry of a refused message that was sent now`).
22h. A message sent into the running turn (021, rule 28) shows as a `User`
    message at its place in the turn, where the agent took it, and never as
    the agent's. Its queued block leaves once that message holds its text; a
    message of the same text that was already there does not remove the block. The
    input's prompt history holds it, and each sent prompt once, also where a
    message sent now overtakes a queued one
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows a steered message as the user's where the agent took it, and drops its queued block`,
    `::keeps the queued block of a message sent now until its own echo, not an older one`,
    `::leaves a steered message with no text out of the prompt history`,
    `::recalls each prompt once after one sent now overtakes a queued one`,
    `::keeps the answer of a turn of no segments that holds a steered message`).
22i. The queued messages of the user (021, rule 31) show in a list over the
    composer, in order, and not in the transcript. A prompt that the daemon
    does not list yet shows in the transcript (rule 95). Each row has the
    buttons Send now, Edit, Move up, Move down and Remove. Tab reaches a row.
    On a row, Enter takes the message back into the composer, ahead of a
    draft. Delete or Backspace removes it, Alt+Up and Alt+Down move it, and
    ⌘Enter or Ctrl+Enter sends it now. A moved row keeps the focus. A refused
    change shows a toast, and the console reads the queue again. A later change
    of the queue takes no focus from another control. A message with no text
    shows `(attachments only)`. Edit gives back no attachment, so it is
    disabled on that row, and Enter leaves the row in the queue
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::leaves a queued message of attachments alone in the queue on Edit`,
    `ui/src/features/sessions/console/composer-attachments.test.tsx::names a queued message of attachments alone`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::lists the queued messages of the session in order over the composer`,
    `::removes, moves and sends a queued message from the keyboard`,
    `::takes a queued message back into the composer ahead of the draft`,
    `::sends the first queued message on Ctrl+Enter from an empty composer`,
    `::sends the draft now on Ctrl+Enter, and leaves the queue as it is`,
    `::shows a prompt typed during a turn only where the daemon lists it`,
    `::reads the queue again when a change is refused`,
    `::leaves the keyboard in the composer when the queue changes after a move`).
22j. A message can carry attachments (rule 22 posts them as `attachments`, 012):
    images, and paths of the session's working directory. The composer shows
    each attachment of the draft by name, with a button that removes it. Send
    takes a message of attachments alone. A message with no attachment has no
    `attachments` field. The console's state keeps the attachments with the
    draft (rule 99g). A draft with an attachment is not an empty input: Enter
    sends it, and answers no permission
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::answers no permission with Enter from a draft of attachments alone`,
    `ui/src/features/sessions/console/composer-attachments.test.tsx::attaches a pasted image, and sends it without text`,
    `::attaches the images chosen in the file dialog, and removes one`,
    `::keeps the attachments of the draft when the console is mounted again`,
    `ui/src/features/sessions/console/composer.test.tsx::sends with Enter and the Send control, and keeps a newline, a composition and a paste`).
22k. While the cursor is in a word that starts with `@`, a list shows the paths
    that `GET /v1/sessions/{id}/console/files?query=` gives for the rest of the
    word, or says "no matching file". The keys and the click are those of rule
    23c. A picked path completes the word to `@path` and becomes a file
    attachment. Removing the attachment leaves the text as it is. While the
    paths of the word are read, Enter picks nothing and sends nothing. A long
    list scrolls inside itself. The caret stays on the line of the picked path
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::keeps the caret on the line of a path completed before a newline`,
    `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::scrolls a long list of paths inside itself, and keeps the console in place`,
    `ui/src/features/sessions/console/composer-attachments.test.tsx::picks no path of an older query while the new one is read`,
    `ui/src/features/sessions/console/composer-attachments.test.tsx::completes an @ word to a path of the working directory and attaches it`,
    `::completes a path on a click, and says where no file matches`).
22l. An image attaches by a paste in the composer, by a drop on the console, or
    from the file dialog of `Attach image` in the plus menu (rule 22e).
    A paste that also holds text pastes the text too. A dropped or chosen file
    that is no image says why it is refused. Where the session's `prompt_capabilities.image` is
    false, the entry is disabled with the reason "This agent takes no images.",
    and a paste or a drop says the same, also for a drop with other files. The Tauri window leaves drops to the
    webview (`dragDropEnabled: false`)
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::attaches a pasted image, and sends it without text`,
    `::lets the text beside a pasted image paste`,
    `::attaches a dropped image, and says why it takes no other file`,
    `::says why a chosen file that is no image is refused`,
    `::says that the agent takes no images when a drop mixes them with other files`,
    `::opens the image file dialog from the plus menu`,
    `::disables the image entry with a reason where the agent takes no image`,
    `ui/src/lib/tauri-config.test.ts::lets the webview take a dropped file, which the shell would else keep`).
22m. A refused input shows its reason over the message box. It keeps the draft
    and its attachments: a refused message with attachments goes back to the
    composer, in front of any newer draft, with each path once
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::keeps the draft and its attachments when the input is refused, and shows the reason`,
    `::puts a refused message in front of the newer draft, with each path once`).
22n. The transcript shows the images and the file rows of a sent message under
    its text. In the packaged app, an image of the daemon shows from a `blob:`
    URL, since rule 46 permits no image from the daemon's address
    (`ui/src/features/sessions/console/composer-attachments.test.tsx::shows the attachments of a sent message in the transcript`,
    `ui/src/features/sessions/trajectory/content-blocks.test.tsx::shows a daemon image of the packaged app from a blob: URL, which it frees after`).
23. The console uses the app's own tokens, in both themes. An Expand control
    opens it in a near-fullscreen modal, and its Collapse control restores
    it to the panel; each move mounts a new pane, which opens a new stream
    and reads the console's retained state (rule 99g).
    Escape inside the console belongs to the console in the panel and in
    the modal alike; Escape outside the console closes the panel or the
    modal. ⌘Escape leaves the console without cancelling or closing
    anything itself: it moves focus to the panel's Close button, or to the
    modal's Collapse button, so the plain Escape that follows closes what
    is now focused. Ctrl-O has no handler in the browser and desktop console
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::moves the keyboard to the pane's Close button on ⌘Escape, and closes nothing`,
    `ui/src/components/panel-sheet.test.tsx::leaves Escape on the board alone and returns focus when the pane closes`).
23a2. Code is a `CodeBlock` (`components/code-block.tsx`), in the Markdown
    renderer's fenced blocks and in the console's tool output, commands and
    diffs. `lib/highlight.ts` resolves a fence's name to a language of
    `@codemirror/language-data`. The block shows that language's label and
    parses the code with its CodeMirror grammar. The tokens take the light
    and dark highlight styles of `lib/highlight-style.ts`. The console's code
    and the task diff viewer share this module, so they share one colour
    scheme. A grammar loads on demand: the block
    shows the plain text first and the same text highlighted once the
    grammar has loaded. The tokens of one text, language and theme are
    computed once. An unknown language is plain text with no label. A diff
    keeps the green added and red removed lines, and a hunk header muted.
    Code has one frame, never a frame inside a frame. A fenced block in a
    message or a thought keeps one light frame, with its language label and
    an icon-only Copy on one caption line, and no header bar. Inside a tool
    call or a permission, the block's `caption` prop names the section: the
    code then has no border, background or header bar of its own, and its
    caption line ends with the same icon-only Copy. Copy puts the section's
    original text on the clipboard and never toggles a fold.
23c. While the input starts with `/` and the cursor is in its first word, a
    suggestion list shows at most 8 of the listed commands whose name holds
    the typed text, each with its name, description and input hint, or says
    "no matching command". No list shows while a permission question waits.
    Up and Down move the pick, Enter or a click or tap on an entry completes
    it into the input, replacing only the command's first word and keeping
    the text after it, keeps the input's keyboard, and Tab keeps
    its browser meaning. Escape closes the list without cancelling the turn;
    the next edit of the input opens it again. A
    picked command is sent as plain text through `/console/input`, as every
    prompt is
    (`ui/src/features/sessions/console/composer.test.tsx::completes a suggestion by keyboard or click and keeps the text after the command`,
    `::completes a suggestion on a click, keeping the composer's focus`,
    `::shows at most eight suggestions, and says none matches`,
    `::closes the suggestions on Escape without cancelling, and opens them again on the next edit`).
25. A session's view has two tabs over one space: the console, open by
    default, and the agent activity feed. The tab is in the URL (`?tab=`);
    the console's tab is `terminal` on the wire, so an older link still
    opens it. The session of a goal's orchestrator has a third tab, Plan, with
    the plan document of the goal (046 rules 37 to 44, 55, 56, and 62 to 64). A tab value that the
    session does not have opens the console.
    Leaving the console's tab closes its stream, and coming back opens a
    new one
    (`ui/src/features/sessions/console/composer.test.tsx::holds one open stream for the console shown, and none once it is hidden`).
    The activity feed of a far session (`far~TASK~SESSION`) stays current.
    Its source daemon does not relay `agent_event` to this stream, so each
    `session_updated` of the session refetches its activity. Its tab reads the
    events again on each mount, and resumes after the newest event it holds,
    so no event shows twice or is dropped. A local session moves on
    `agent_event` alone and keeps the cache it has
    (`ui/src/events/dispatch.test.ts::refetches a far session's activity when its session moves, read from the source daemon`,
    `::leaves a local session's activity alone on its session_updated, which only agent_event moves`,
    `ui/src/features/sessions/session-activity.test.tsx::reads a far session's events again when its tab mounts, though the cache holds them`,
    `::resumes after the cached events on remount, so each event shows once`).
26. The sessions list shows the pin the session was launched on
    (`<agent>:<model>`): the row cuts the model id in the middle when needed,
    keeps the effort after an `@` readable, and its hint holds the whole pin
    (`ui/src/features/sessions/sessions-list.test.tsx::keeps the effort beside
    a middle-cut model and gives the row a whole-pin hint`).
27. A row of the Needs attention popover for an agent blocked on a permission or an
    input prompt opens that session's console with `?focus=`, so the
    console's input box takes the keyboard on arrival.
27a. The Needs attention popover has a View all action that opens a wider
    drawer over the same attention list, order and targets, and leaves the
    popover as it was
    (`ui/src/features/goals/attention-header.test.tsx::opens a drawer from View all and filters a goal-less item by goal`).
    Each row shows its whole subject, explanation, affected work and an action
    label that names where the row goes — console, task, session, pull request
    or repositories
    (`ui/src/features/goals/attention-header.test.tsx::labels a console row and a task row by where each one navigates`).
    Picking a row navigates to its target and closes the drawer
    (`ui/src/features/goals/attention-header.test.tsx::navigates to the row target from the drawer and closes it`).
    Goal and reason filters narrow one list, and "No goal" keeps goal-less
    items reachable
    (`ui/src/features/goals/attention-header.test.tsx::narrows the drawer list by reason and counts what is shown`).
    The drawer keeps items under a partial read and says so, and says when a
    read failed with nothing loaded
    (`ui/src/features/goals/attention-header.test.tsx::keeps items and reports a partial read in the drawer`,
    `ui/src/features/goals/attention-header.test.tsx::reports a failed read in the drawer when nothing loaded`).
    Closing it returns focus to the trigger
    (`ui/src/features/goals/attention-header.test.tsx::returns focus to the trigger when the drawer closes`).
28. Above the console, a session blocked on a permission or an input prompt
    shows a banner that says where to answer: the picker in the console for
    a permission, and the question's message in the console for a question
    (rules 93 and 94). A session that has
    ended while blocked is told to resume first. No other attention reason
    shows the banner.
29. The typed keyboard chords (`n`, `g` then a letter, `?`, `[`) are ignored
    while a field, an editor or a session console's input box has the
    keyboard. The
    held ⌘ chords (⌘K, ⌘,) are not: they fire from a field or a session's
    console too, the same as every browser's own ⌘K, but neither fires
    while a dialog or a menu is up. A focused trigger for a closed row menu
    passes these chords to the window. `n` opens the New dialog (rule 146), which
    binds ⌘1, ⌘2 and ⌘3 of its own while it is the top dialog.
30. The agents screen has one tab per agent of the selected hosts, named by its
    agent id: every agent that `GET /v1/agents` or `GET /v1/acp-agents` reports
    on any of them, the configs first in the daemons' order. 043 rule 50 says
    which agents have no tab. A tab is every
    selected host at once, with no switcher chip per host, and `local` is read
    beside the selected hosts, since it owns the flags, the rank and the
    availability of every model (037). Each tab holds the agent's extra flags and the
    models of the catalog whose `agent_id` is that agent, one row for each
    model `id`. The flags shown are `local`'s where it lists the agent, else
    the first selected host's, and a Skeleton stands for them, and disables
    the Edit flags icon, until `local`'s agents answer (rule 113). The flags are
    in one row with the version of the agent and its actions: Edit flags and
    Upgrade are icons, and Uninstall is in the menu (rule 149). A flag edit replaces the list whole through
    `PUT /v1/agents/{id}` on `local`, even for an agent only a remote host
    reports, and the dialog and the toast name `local` while several hosts are
    selected. No note names a host whose flags are not `local`'s yet. While a
    named host is listed, the note of rule 65 shows under the tabs. Refresh in
    the header calls `POST /v1/acp-agents/refresh` once on each selected host, and then on
    `local`, so that the ranking it starts reads the probed hosts. The call downloads the index and probes the agents again (043 rule
    42); on its answer the agent configs, the ACP agents and the models are
    all reloaded, since a rediscovered agent can move any of the three. The
    control shows a pending state until every host has answered, and only then
    are the three reloaded, also where a call failed. A failed call is toasted.
    The ranking that `local` starts (011, rule 17a) goes on after that: a note
    beside the control, from `GET /v1/models/ranking` of `local` and
    `model_ranking_updated`, says "Ranking models: N of M" while it runs, with
    N the questions that ended. Each such event reloads the models of `local`,
    so a rank shows when its answer arrives. Once it ends, the note says how
    many models got no rank, and its tooltip names them; it shows nothing
    where none failed. Its tooltip says that the
    refresh ranks each unranked model in the background when a default
    decision model is set.
    It also says how many
    models are turned off, over the selected hosts and once every one has
    answered; each tab keeps its own model count, one for each model `id`.
30a. A tab's header lists what each selected host's discovery made of the
    agent, from `GET /v1/acp-agents`: `ready`, with a badge for each degraded
    capability (`no_efforts`, `no_restart_resume`), `rejected` with its
    `rejection_reason`, or `not installed`. A line also has the installed
    version and the operation of its host (043 rule 52). Each line names its host with `HostLabel` where rule 74
    shows hosts on rows, and names none under one selected host.
30b. A model's row merges the selected hosts' copies. Its `rank` and `enabled`
    are `local`'s where `local` lists the model, else the first host's that
    does. Until `local`'s catalog answers, a row shows a Skeleton for both, is
    not muted for a model that is off, offers no row menu, and the Rank and
    Available filters are disabled (rule 113). An Efforts column lists the efforts of every host that offers the
    model and marks the default one "(default)". Where several hosts are
    selected, a Hosts column shows a `HostLabel` for each host that offers the
    model, and says "rank differs from the settings daemon", "available differs from the settings daemon"
    or both beside a host whose copy is not `local`'s yet. A model `local` does
    not list has no difference to show. A `host_updated` of `local`'s stream
    whose `sync.last_in_sync_at` moved reloads the models of that host, so the
    note goes when the push of `local`'s rank has landed.
30c. The shown agent's header filters narrow the table's rows on the client: a text search
    over the id and the description, Rank (All, Flagship, Frontier, Balanced, Fast, Local,
    Unranked), Available (All, Available, Off) and, where several hosts are
    selected, Host. Every control must agree for a row to stay. Clear filters
    shows while one is on and resets them all, and the table says no model
    matches when the filters leave none.
30d. A leading checkbox column selects rows. A row's checkbox is named
    "Select <model id>". A Shift-click selects every row between the last one
    clicked and the one clicked, among the rows the filters show. The header
    checkbox, "Select all models", is checked, indeterminate or unchecked for
    the rows the filters show, and a click selects or lets go of all of them.
    A row a filter hides is let go. The selection belongs to the open tab and
    ends when the tab changes.
30e. Selecting a row shows a bulk bar with the count of selected models, a
    Rank control (Flagship, Frontier, Balanced, Fast, Local, Unranked), Turn on and Turn
    off for Available, and Clear. The bar writes one
    `PUT /v1/models/batch` to `local` with an entry for each selected model in
    row order: `rank` as its lowercase word or `null`, or `enabled`. Rank
    and Available show the saved values. A row menu offers Turn on or Turn
    off and a Rank submenu. The submenu shows each rank's meaning, Unranked
    and a check on the current rank. The menu writes `PUT /v1/models/enabled`
    and `PUT /v1/models/rank` to `local`, including for a model only a remote
    host offers. Each answer is written into the cached model list of every
    host read, so a control does not flicker back, and only `local`'s list is
    refetched. An outcome is toasted, and a refusal is toasted with the
    daemon's message, `409` for a Turn off that would leave no model on
    included, and leaves the selection as it was.
    Tests in `ui/src/features/agents/agents-hosts.test.tsx`:
    “makes one tab and one row of an agent and a model two hosts share, with no switcher chips”,
    “keeps the tab an agent has on a host that lists it only through its ACP discovery”,
    “shows what each host's discovery made of the agent, each host by its pill”,
    “says a host rejected the agent, and why”,
    “names no host in the ACP status where one host is selected”,
    “names local in the flags dialog and writes the list to local, for an agent only a host lists”,
    “names the hosts that offer a model in its Hosts column”,
    “writes a switch to local, whichever host the row came from”,
    “keeps the rank of a model only a remote host offers where it was picked, with no flicker”,
    “keeps the models selected on a tab only until the tab changes”,
    “holds back a host's rank and switch until local's catalog answers”,
    “holds back a host's flags until local's agents answer, and offers no edit meanwhile” and
    “toasts a model switched, and a rank the daemon refuses”;
    in `ui/src/features/models/model-table.test.tsx`:
    “shows the efforts of a model and marks the default one”,
    “has no Hosts column where one host is read”,
    “has a Hosts column where several hosts are read”,
    “names the host whose rank is not local's yet”,
    “narrows the rows by text over the id and the description”,
    “narrows the rows by rank, unranked included”,
    “narrows the rows by whether they are available”,
    “narrows the rows by host over several hosts”,
    “clears every filter at once, and offers that only while one is on”,
    “shows the bulk bar with the count only while a row is selected”,
    “selects the rows from the last one clicked to a Shift-clicked one, among the rows shown”,
    “ranges only over the rows the filters show”,
    “shows the header checkbox unchecked, indeterminate or checked for the rows shown”,
    “selects only the rows the filters show with the header checkbox”,
    “lets go of a row a filter hides”,
    “clears the selection with Clear”,
    “ranks every selected model in one batch, in the order of the rows”,
    “clears the rank of the selected models with Unranked, sending null”,
    “turns the selected models on and off, and says how many”,
    “writes to local alone, for a model only a remote host offers” and
    “says the daemon's refusal, and keeps the selection”,
    “shows a Skeleton, not a host's rank and switch, while local's catalog loads” and
    “filters on no rank or switch while local's catalog loads”,
    “mutes no row for a host's %s switch while local's catalog loads” and
    “mutes a row local turned off once its catalog answers”; the merge itself in
    `ui/src/features/models/merge-models.test.ts`:
    “takes the rank and the switch of local where local lists the model”,
    “says which host differs from local, and in what” and
    “joins the efforts of the hosts and keeps the default one marked”; the
    page over a batch in `ui/src/features/agents/agents-page.test.tsx`:
    “turns the selected models off through one batch write, and shows the answer in the rows” and
    “says the daemon's refusal of a batch, and leaves the rows selected”.
30f. A gateway row is a model with a `gateway`. Its rank is fixed. A bulk
     rank leaves gateway rows out of its batch, and the Rank control of the bulk
     bar is disabled where only gateway rows are selected. The bar then says
     that the rank of a gateway model stays local. Turn on and Turn off still
     write every selected row.
31. A session panel shows a reported context window as `<used> / <size>`,
    using the compact spelling of token figures, beside a 4rem meter of how
    much of it is used. It shows no context fact before the agent reports
    one.
31a. A cost shows beside the token figure: on the goal line, the task row,
    the task card, the task and goal panel facts, the session panel facts and
    the sessions table. On the goals board it has a column of its own (rule 141). It is the `cost_usd` of the `usage` object of the
    figure (012). `formatCost` (`ui/src/lib/format.ts`) spells the amount as
    the CLI does (014 rule 68): `$1.42`, `<$0.01` below one cent, and the
    units of the token counts from $1000, such as `$1.2k`. Past `$999T` it
    reads `>$999T`, so that no amount makes a long figure. An
    estimated cost (`cost_estimated`) starts with `~`, its accessible text says "estimated
    cost", and the figure's hover marks its `Cost` row "estimate". An empty
    cost shows no figure and no zero.
32. Every session outside a cancelled goal offers Switch beside its session
    actions. Its dialog starts on the session's pin, checks the pin's
    `<agent>:<model>` shape, and posts its model and optional effort to
    `POST /v1/sessions/{id}/switch`. A refusal shows the daemon's message; a
    successor id replaces the open session while a same id leaves it selected.
    A switched session links to the session it continues
    (`ui/src/features/sessions/session-actions.test.tsx`).
    The menu More session actions of the session panel holds Open console, Switch,
    Resume session on an ended session and Kill session on a live one (rule 149). While a resume is on its way, the
    menu trigger has the mark "Resuming session". Open console does what "Open console" does in rule 64, on the host of the
    session. The panel heading copies the session id from one button, with no menu beside the id
    (`ui/src/features/sessions/session-actions.test.tsx::opens the console of a session that is %s, on its host, from the menu`,
    `::marks the menu while a resume is on its way`,
    `::copies the session id from one button of the panel heading, with no menu`).
33. Each model's Rank cell shows its `rank` from `GET /v1/models` as text:
    `flagship`, `frontier`, `balanced`, `fast`, `local`, or unranked where it
    is `null`.
    The Available cell beside it shows a badge. The Rank submenu of the row
    menu marks the current rank. A pick of one of the five there, or of
    Unranked to clear it, sends `PUT
    /v1/models/rank` to `local` (rule 30e) with the model's id and the lowercase rank word (or
    `null`) in the body — never the id in the path, since a model id carries
    `:` and, for opencode's, `/`. The submenu says what each rank
    means, in one line apiece: the orchestrator staffs the smallest ranked
    model a task earns, with `local` off that ladder — staffed only where a
    task names it — and an unranked model still usable. A write patches the
    row from the daemon's answer through the same `models` query key that Turn on
    and Turn off use, and a refusal is toasted rather than swallowed, and the
    cell keeps what the daemon still says.
33a. The Rank cell of a gateway row shows `local`. Its menu has a disabled
     Rank item with the reason "A gateway model is always local", in place of
     the submenu.
34. The Permissions screen's AI tab holds one card, "AI". Its header is one
    row: the title, a state badge — `disabled`, `ready` or `unavailable` —
    the enabled switch, and "Test a request" as an icon button of the shared
    header actions (rule 149), with a tooltip and an `aria-label`
    carrying its full text. One line below the header says what the state
    means: the model is off, the model and the gateway that answer (and that
    they are the default decision model, where they are), or that
    requests go to the console, with the daemon's reason. The switch is
    labelled "Enable the AI permission model" by its own `aria-label` rather
    than by visible text. A Model section holds the Gateway and Model selects
    side by side across the card's width. The Gateway select offers each AI
    gateway (042), and a pick sends the gateway with a null model. The Model
    select offers only the decision models of that gateway, and a pick sends
    the model alone. Each select shows a Skeleton until its list arrives
    (rule 113), keeps a selection that its list does not have, and says below
    it why it offers nothing. The selects show the own selection. Below them,
    one line names the model in use and says when it is the default, or says
    that no model is in use. The "Use the default" button beside it sends a
    null gateway and a null model, and is disabled where both are null. The
    card of another host names that host's model in use, with "(default)" for
    the default. A Thresholds section
    holds the allow and deny thresholds as one range control, a two-handle
    slider from 0 to 1 in steps of 0.01 whose track is cut into a green Allow
    zone, an amber Ask zone and a red Deny zone the handles cannot cross,
    with the zone names Allow, Ask and Deny in a row above the track,
    centered on each zone and hidden where its own zone is too narrow, and
    the two number inputs in one row below the track, never cut at the
    card's edge — "Allow threshold" ("Allow up to") with a green dot at its
    start and "Deny threshold" ("Deny from") with a red dot at its end, each shown to four fixed decimals,
    step 0.0001 — that stay in step with the handles while either is dragged
    or typed into, the digits settling to four decimals on mount, after a
    drag and after a commit, and left alone while typed into. The
    Model and Thresholds headings use sentence case, medium small text, and a
    rule below. Every control sends its own change the
    moment it is made, there is no Save button, and a handle sends once, on
    release, never on every drag step — and a refusal is toasted with the
    daemon's own message and puts the control back to the row the daemon
    still holds, the same as the agents screen's flag editor and Rank
    submenu. The `ai_permissions_updated` event (012, 022) patches the same
    query key any of those writes does, since the row has no list beside it. An
    AI gateway event reads the status again, since its state is what the
    gateway answers
    (`ui/src/features/permissions/permissions-page.test.tsx::puts the title,
    the badge, the switch and the test button in one header row`, `::drops
    the old description line under the title`, `::shows the Model and
    Thresholds section headings`, `::opens the test dialog from the header's
    Test a request button`, `::the state > says the model is off`, `::the
    state > names the model and the gateway that answer`, `::the state > gives
    the daemon's reason for a model that cannot answer`,
    `ui/src/features/permissions/ai-card.test.tsx::renders the test button
    icon-only, with a tooltip naming it`,
    `ui/src/events/dispatch.test.ts::replaces the cached status whole, so a
    card that read unavailable reads ready`). The repository dialog's
    `PERMISSION_MODES` gains `ai`, and an `ai_disabled` refusal on it lands on
    the permission-mode field, naming the Permissions screen rather than the
    daemon's own CLI-flavoured words.
35. The Permissions screen's Learned tab lists every learned approval
    (`GET /v1/permissions/learned`, filtered by `?repository=` when the URL
    carries one), its actions column pinned to the trailing edge (rule 138):
    the repository by its
    folder name — the last path segment, a `title` of the full path on the
    cell — the tool name and the kind each cut with an ellipsis and a `title`
    of the full value, a Request column after Kind reading the `command` of a
    shell call or the `file_path` or `path` of a file call from the row's own
    `tool_call.rawInput` — where the daemon keeps the agent's own arguments
    (`crates/ariadne-daemon/src/acp.rs`), never on the call itself — else the
    call compacted to one line, cut with an ellipsis and a `title` of the full
    text, the source (`console` or `manual`), the level, family, normalized
    key and scope beside the tool. The key is one line with an ellipsis and a
    `title` of its full value, the AI
    label and danger where the model scored the row, and how long ago it was
    learned. A row is a Tab stop that opens its detail on Enter or Space as
    well as a click, under an accessible name of its tool and its repository's
    folder. The repository filter's trigger and its options show the same
    folder name, each option's full path underneath it in muted text and on
    the trigger as a `title`; the popup is wide enough for a full path rather
    than the trigger's own width, and a `?repository=` id the registry does
    not carry still shows a readable label instead of an empty trigger. A
    filtered empty state offers Clear filter, which drops `?repository=`. The
    tab shows no row count above the table. The row menu's Open shows the
    detail, and its Remove removes the row (`DELETE .../{id}`) after a confirm
    naming the repository's folder and the row's own request rather than only
    the tool name. A refusal is toasted with the daemon's own message rather
    than held on the dialog. A row opens a detail sheet with the facts of rule 151: the
    repository's full path, its level, family, normalized key, risk tags and scope, the stored `tool_call` and
    `options` pretty-printed for a console row (a manual row says none was
    recorded), the selected option, and, where the model scored the row, the AI label,
    both probabilities, the danger, both thresholds, the cap and the risk
    tags — the same facts the row's own AI score column carries, in full. A
    fact the model did not give does not show. Its
    Scope control selects This repository or All repositories and sends only
    `scope` to `PUT /v1/permissions/learned/{id}`. A refusal toasts the
    daemon's message and restores the stored scope.
    Which tab is
    open lives in the URL — `?section=learned` or `?section=ai`, apart from the
    `?tab=` of a panel open beside it. Learned is the default, since it is where every mode leaves what it
    decided — and the repository filter lives beside it as `?repository=`
    (`ui/src/features/permissions/permissions-page.test.tsx::opens the Learned
    tab when the URL says nothing`, `::puts the picked tab on the URL`,
    `ui/src/features/permissions/learned-tab.test.tsx::shows a row's tool
    name, target, selected option outcome, created and updated`,
    `::shows each row's level, family, key and scope, cutting a long key to
    one line`, `::shows every field, with the tool call, the options and a
    null output as JSON`, `::sends only scope when widening a row to all
    repositories`, `::toasts a scope refusal and restores the saved value`,
    `::shows the output's label, both probabilities, danger, both thresholds,
    the cap and the tags where the model was called`,
    `ui/src/events/dispatch.test.ts::patches created and updated details and
    refetches lists`).
36. The AI tab's card carries a "Test a request" button at the end of its
    header.
    It opens a wide dialog for `POST /v1/permissions/ai/test`: Title, Kind,
    Input (JSON, at least six rows), Options (one name per line), Locations
    (one path per line) and Workspace fields. Title is the tool call title the
    model sees, such as the command, `Edit <path>` or `Fetch <url>`, never the
    tool name, and its help text says so. An empty Locations or Workspace sends
    `null`; a workspace gives the daemon the root for deriving whether a path
    is outside it. The dialog is prefilled with the Run the tests example:
    title `npm test`, kind `execute`, a `command` with a `description`, the
    options `Yes`, `Yes, and don't ask again for npm test * commands` and
    `No`, and the workspace `/Users/user/.ariadne/worktrees/goal/task`. Only
    the fields scroll on a short window, with focus-ring padding and a
    reserved gutter so a Linux scrollbar covers no field;
    the header and footer stay in view and no width shows a horizontal scrollbar.
    Input is pretty-printed JSON and resizes vertically only. The title row
    holds an Examples picker beside the title, clear of the close button, that
    fills all six fields from ten cases in the shape a real `claude-acp`
    request has: Run the tests, Edit a file in the worktree, Read a file
    outside the worktree, Write the shell startup file, Fetch a page, Search
    the web, Read the task, Complete the step, Pipe a script to the
    shell and Send SSH keys to a paste site. Each carries the three real
    option names, the input path in Locations where a real request has one,
    and the generic workspace. Test is the dialog's primary button and Cmd/Ctrl+Enter runs it. Test
    sends exactly what the fields hold, is disabled while the JSON does not
    parse (a field error says so) or the model is off, and shows a pending state
    while it runs. The footer holds the polite result at the left of Test: a
    badge in its zone's own colour — green Allow, amber Ask, red Deny — the
    allow and deny probabilities out of `probabilities`, to two decimals, and the
    labelled danger to four decimals with tabular digits. Where the daemon derives
    them, the result also shows the operation and one badge for each risk tag. A
    capped result shows `capped by <tag>` beside its Ask badge and danger. The same danger also
    becomes the range control's marker (its `danger` prop, 32) after the dialog
    closes. The label is never the response's own: it is worked out here from
    that danger and the thresholds currently shown, by rule 28 of 022 (at or
    under allow is `allow`, at or over deny is `deny`, between is `ask`), so a
    threshold dragged or typed afterwards relabels the same score with no second
    call. An `ai_error` answer shows "No answer: <ai_error>" in the footer,
    wraps without moving Test out of the dialog, and draws no marker. The footer
    also shows the model-off hint. A refusal is toasted with the daemon's own
    message (`ui/src/features/permissions/ai-test-panel.test.tsx::opens
    prefilled with the npm test example, in the shape a real request has`,
    `::the example picker > sits in the header and offers the ten examples`,
    `::keeps the fields in a scroll region between the header and
    footer`, `::uses a wide dialog and lets Input resize vertically`,
    `::the example picker > fills every field of the %s example`, `::sends
    the example's locations, options and workspace`, `::sends manually edited
    title, kind, options and locations one per line`,
    `::runs the test when Cmd or Ctrl+Enter is pressed`, `::shows the label and danger in the polite footer
    result`, `::shows the allow and deny probabilities in the footer result`,
    `::shows the operation and each risk tag in the footer result`,
    `::shows the cap beside an ask
    result`, `::keeps the existing result when no derived facts are present`,
    `::shows 'No answer: <ai_error>' in the footer, with no
    label`, `::shows a field error on invalid JSON and disables Test`,
    `::shows the model-off hint in the footer and disables Test`, `::toasts the
    daemon's own message on a refusal`,
    `ui/src/features/permissions/ai-card.test.tsx::draws the marker and the
    label from a test result`, `::relabels the same danger once a threshold
    moves, with no second call`, `::draws no marker for an ai_error answer`).
37. The Dashboards screen is at `#/dashboards`, titled `Dashboards`, last in the sidebar
    (023). Its header holds a dashboard picker over `GET /v1/dashboards`
    (`qk.dashboards.list()`) and a Reset action; the rest of the screen is
    an iframe over a Perses dashboard, rendered by the `ui/dashboard`
    package. Picking a dashboard from the picker is kept in the URL as
    `?dashboard=`, defaulting to the shipped `default` dashboard, or the
    first the list answers with where that name is absent. Reset opens
    a confirm dialog (`ConfirmDialog`) whose confirmation sends
    `POST /v1/dashboards/{name}/reset`; the action itself is disabled while
    the picked dashboard's `document_is_default` is true, since there is
    nothing to go back to. The iframe's `src` is `/dashboard/`, queried with
    `daemon` (the configured daemon URL), `dashboard` (the picked name) and
    `theme` (the app's resolved light or dark theme, as it was the moment
    this `src` was last built) — same-origin in a packaged build, where it
    is this package's own build under the app's `dist/`, and in development,
    where the main dev server proxies `/dashboard` to this package's own dev
    server. `src` is rebuilt, reopening the iframe, only on the daemon or the
    picked dashboard changing — never on a later theme change alone, since
    assigning a new `src` navigates the iframe the same way a typed address
    would and would throw away whatever is open in Perses. Two
    `postMessage`s keep an already-open iframe in step instead:
    `{type: "theme", theme}` on every resolved-theme change after the first
    paint, and `{type: "reload"}` when the shown dashboard's own `updated_at`
    moves under it without the picker's own selection changing — an edit
    saved from another window or the CLI, landing here as a
    `dashboard_updated` event the dispatcher already patched into the row
    `qk.dashboards.detail(name)` (`dashboard_created` and `dashboard_updated`
    patch the detail and invalidate `qk.dashboards.lists()`;
    `dashboard_deleted` removes the detail and invalidates the lists too,
    reading the name off its own payload — the daemon sends the whole
    `DashboardDto` there as well, not the generic `DeletedDto` every other
    `*_deleted` event carries, since a dashboard has no id of its own for
    that to name). A
    `{type: "reload"}` has the iframe read the dashboard again and show that
    document in a fresh `ViewDashboard`, since Perses's own internal store
    only ever reads what it is given once, as its starting state, and a
    changed prop alone never reaches it. Inside the iframe, `ui/dashboard`'s
    own `Page` reads its three query parameters,
    supplies Perses's `DatasourceApi` with one global Prometheus and one
    global Loki datasource, each `directUrl` the daemon's own address — which
    serves the standard Prometheus API under `/api/v1/` and the standard
    Loki API under `/loki/api/v1/` at its root — loads
    `GET /v1/dashboards/{name}`, renders Perses's `ViewDashboard` in the
    view or edit mode spec 036 rule 10 decides, and saves an edit through
    `PUT /v1/dashboards/{name}` from `ViewDashboard`'s own `onSave`.
38. Toasts show at the bottom left, clear of the header and the pane
    (`ui/src/components/ui/sonner.test.tsx::renders toasts at the bottom left`).
39. The goals screen has one global "Tasks" heading in the screen header, with the number of
    shown task rows, the tasks of folded goals included. The number is a
    badge beside the word, and the heading's name is "Tasks (N)". Below 72rem
    of header, the badge shows without the word. The board
    draws no frame around the list. The board is one
    list, and each shown task is one full-width row. Active hides finished
    and cancelled tasks; All, Finished and custom filters show every task in
    each matching goal. Progress counts use all tasks, and show only where all
    tasks are loaded (rule 57b). Rule 145 keeps its review and babysit rows out
    of these counts.
    Rule 141 states the rows and the columns of the board, rule 142 its
    widths, rule 143 its `Group` control, rule 144 its `Tree` toggle and rule
    145 its review and babysit rows. The
    groups and the goal lines below are those of `Group` on `Goal`.
    The board shows a state as an icon, not a pill. A task row shows one
    coloured icon for every status: pending a clock, ready a play circle, in
    progress a spinner circle, finished a check circle, failed a cross circle,
    cancelled a ban sign, and a stalled task a warning triangle in place of its
    status. A goal line shows its status the same way: planning a compass,
    active a spinner circle, completed a check circle, cancelled a ban sign.
    Each state has its own shape, so colour is never the only carrier. The icon
    takes its colour from the `status-*` tokens of `ui/src/index.css`, and the
    muted foreground for cancelled; no token is added. The icon's accessible
    name is the status word ("Pending" for a waiting row, "Stalled" for a
    stalled one), and its tooltip leads with it and adds the detail, such as
    "Waits for N tasks to merge". A row whose execution owner is unconfigured shows a
    warning icon named "Unconfigured worker", with the words in its tooltip,
    in place of the text. The panes keep the state pill with its word
    (`ui/src/features/goals/goal-board.test.tsx::shows each task state as its own coloured icon with the word as its name and tooltip`,
    `::shows a stalled task as a warning icon`,
    `::names a waiting task's icon by its state word and keeps the dependencies in the tooltip`,
    `::labels a far task of an unconfigured worker as an unknown host on its row`,
    `::shows each goal state as its own coloured icon`,
    `ui/src/features/tasks/task-panel.test.tsx::shows the task's state in the pane as a pill with its word`,
    `ui/src/features/goals/goal-panel.test.tsx::shows the goal's state in the pane as a pill with its word`).
    The rows of one goal are adjacent, in a named group (`<goal>: Tasks`). A gap
    separates one group from the next. A task with no goal is a group of one
    row, but for a review or babysit that stands under its original task (rule
    145). Each task row names its host by rule 74, in a goal or not, and a goal
    line names none.
    The groups sort in three bands: the groups that need the user, then the
    live groups, then the finished or cancelled groups. A goal needs the user
    when its orchestrator or one of its agents has an attention flag, or one
    of its tasks failed. A stalled task alone lifts neither its goal nor
    itself in this order, because Ariadne still tries to recover it (009);
    `State` and `None` do count it (rule 143). In a band, the group with the newest
    `updated_at` is first. A task with no goal sorts by its own state and its
    own `updated_at`, by the same rule. A review or babysit under its original
    task has no place of its own in this order (rule 145).
    Each goal has one goal line above its rows, visible at rest, with no
    hover and no focus. The line has no background, no border and no dashed
    line, and the board draws no frame around the rows of a goal. The goal
    line is: a fold chevron, the title as a link to `?goal=`, the status,
    `done/total`, the orchestrator attention badge, and the tokens and the
    cost of the goal in their columns (rule 141). The keyboard reaches the chevron and the
    link. The title's tooltip gives the full title, each repository as
    `path [base_branch]`, the created time, and the progress as done against
    failed and stalled. The line has no progress bar and no repository
    summary.
    A goal with no shown task is its goal line, then one muted line with the
    state text and no border. The state text is "Tasks are not loaded" (rule
    58), "No tasks yet — the orchestrator is still working" for a planning
    goal, "No tasks", or "No active tasks" where Active hides every task of
    the goal. Unfolding to no shown task leaves the keyboard on the chevron.
    A folded goal is its goal line with the one-line summary text in place
    of `done/total`, no border and no task row.
    Finished and cancelled goals start folded, and the fold the user picks
    for a goal is kept in `localStorage`.
    Attention blocks: an unfolded goal shows, below each task row, one block
    for each attention item that names the task, or one of its sessions
    through the shared sessions list. An item that names many tasks shows one
    block below each. Directly below the goal line, it shows one block for each
    item that names the goal, or a session of the goal with no task. A task
    with no goal shows its blocks below its row. A folded goal shows no block,
    and its goal line keeps the attention badge. A block is the drawer row
    (`AttentionBlock`, shared with the popover and the drawer): the reason,
    the summary, the required action, the age, the affected links, the target
    link and Dismiss. A question of any form (rule 59) shows its
    message and the console's form card. The list that holds the blocks has a
    2px left border in the `status-warn` token, which both themes define; the
    drawer row and the host picker's drop down keep their look
    (`ui/src/features/goals/attention-blocks.test.tsx::marks each attention block with a left border in the warn colour`).
    The blocks come only from `GET /v1/attention`, also during an
    incomplete read, and follow its query with no new polling and no new
    stream. The blocks keep the columns and the widths of rules 141 and 142, and each link
    and button of a block takes a tab stop.
    A task card is three contained rows, for every status, in the goal
    panel. Finished cards have green borders, cancelled cards gray borders,
    and failed cards red borders. Its target minimum width is 18rem (about
    288px), and a card shrinks inside a narrower panel. The card is a CSS `@container`, so its own width decides what is
    drawn, and no row overflows. Row 1 is the title (two lines with an
    ellipsis, long unbroken text wrapped), the session attention badge and
    one state badge: "Waits for N tasks" for a pending or ready task with
    dependencies, "Waits" without, "Failed" with the task's `reason` in its
    tooltip, "Stalled", or "Cancelled"; a task under way and not stalled shows
    none. Badges shrink to their dot on a narrow card, and keep their full
    text in tooltips and the accessible description. Row 2 is on one line for
    every status, finished and cancelled included: one circle per step of the
    goal joined by arrows, with a step's name beside it. A check is a step
    before the current one, a filled circle with `aria-current="step"` is the
    current one, a ring is one after it; a finished task shows every circle as
    a check and a task with no step every circle as a ring. The current step's
    name stays while the other names hide first as the card narrows; a
    workflow of more than five steps also folds the steps more than one from
    the current one behind an ellipsis. Each circle's tooltip names the step,
    its description, and its agent's model, effort and skills, with a link to
    the agent's session, or says "none staffed". The agents are not on the
    short row (012), but for the one agent of a task with no workflow: the card and the board row read the whole task from
    `GET /v1/tasks/{id}` when the pointer or the focus first comes to them. A
    tooltip shows a Skeleton for the agent until that read answers, and
    "agent not loaded" when it fails. Row 3 is anchored at the card bottom. It is one line where its
    parts fit, and two lines on a narrow card where they do not (below): the
    task's token figure, with its cost (rule 31a), (`↑input share ↓output`, including zero, rendered by
    the goal line's own `TokenFigure` at every width; its hover names
    Input and Output and lists one row per workflow step, and it is not a tab
    stop) at the left, then, when the task has a `pr_url`, a compact PR link
    (icon and `#number`; a real anchor outside the card's link with no tab stop,
    and the hidden hints still name the request), then last activity at the
    right end. A review or babysit task shows its goal's request through its `pr_url` (012 rule 3). The PR link and the time never overlap. The
    token figure gives way first: it goes onto a second line, with its cost,
    before any part of the cost is cut. The link and the time stay on the
    last line. The time shortens ("3 minutes ago" to "3m") and truncates as the card narrows. Last
    activity is the latest of the task's `updated_at` and the
    `last_activity_at` of every session of that task, previous ones included
    (read from the shared sessions query, which the event stream already
    keeps fresh), and is `updated_at` when no session has activity. Model
    names appear only in tooltips and the accessible description, which also
    lists the whole workflow, the reasoning effort and per-agent usage. The
    card shows no branch, merge commit or dependency icon, is one link to
    `?task=` with one tab stop, and keeps its border order: finished, cancelled or failed status, attention,
    stalled. The goal panel's task list shows
    the same card (`ui/src/features/tasks/task-card.test.tsx`).
    The edit dialog reads the whole task before it shows its form, with a
    Skeleton first, and an error with Retry where the read fails.
40. The task panel of a stepped task draws one workflow section under its
    facts, in place of a separate Agents fact and step strip: a track of
    nodes, one per column in order, and under each node the column's title,
    its agent's skills, model and effort, and a link to its live session —
    every column at once, nothing to open, and no column description. A
    node's state — done, current or pending — is a colour paired with an
    icon and a text label (a check, a pulsing dot, an empty ring; the label
    read to assistive technology), never colour alone, and the current node
    carries `aria-current="step"`. There is no author or reviewer fact. The
    history names a step move by its `from_step` and `to_step` columns.
40a. A remote task panel uses its saved source title and workflow when no
    worker goal exists. A host that cannot be reached marks progress as
    potentially stale (`ui/src/features/tasks/task-panel.test.tsx::shows the saved source and workflow when the worker has no goal`,
    `ui/src/features/tasks/task-card.test.tsx::shows the colored remote host and its unreachable state`,
    `ui/src/features/goals/goal-board.test.tsx::shows the execution host of a projected task in its row`,
    `ui/src/features/command-palette/hosts.test.tsx::shows a source projection and worker response as one task`).
    Source navigation and worker labels match daemon identities to configured
    hosts; an unmatched worker is labelled unconfigured. Cancellation and
    retry feedback names the returned status; a failed retry response says the request
    awaits worker acknowledgment rather than claiming recovery
    (`ui/src/features/tasks/task-card.test.tsx::labels a projected task by worker identity and keeps the source route`,
    `::labels an unresolved execution owner as unconfigured`,
    `ui/src/features/tasks/task-action-feedback.test.tsx::reports cancellation response %s`,
    `::reports retry response %s`,
    `::reports a retry request awaiting worker acknowledgment`). Worker
    drafts use their saved workflow without reading the goal. Their disabled
    repository picker shows the assigned repository from the worker catalog.
    Remote cancellation waits for the daemon
    (`ui/src/features/tasks/hosts.test.tsx::opens the source goal from a worker task through the matching daemon identity`,
    `::edits a worker draft using its saved workflow without a goal`,
    `ui/src/features/sessions/hosts.test.tsx::links a worker session to its source goal without reading a worker goal`,
    `ui/src/features/tasks/task-panel.test.tsx::keeps remote task progress while cancellation is pending`,
    `ui/src/features/sessions/hosts.test.tsx::names a worker session by the task's saved workflow`,
    `ui/src/events/dispatch.test.ts::refreshes the source goal usage when a remote task changes`).
41. The task form shows one row per column of the goal's workflow, prefilled
    with the column's skills, with the column's preferred rank beside the pin
    picker, and sends `agents`, seat `agent` and the column's `step` each, on
    create and on edit, where an edit replaces the whole list; a goal with no
    steps gets no staffing row at all.
The task form starts with title and Markdown description. It places repository,
agent settings, and dependencies in that order where applicable. Rule 146 gives the
order of the New dialog.
The repository picker searches paths. Goals retain pick order; a new task picks one
repository, and an edited task shows its assigned repository without allowing changes.
Required model pickers name the agent that needs a model and prevent submission until
all models are selected (`ui/src/features/tasks/task-form-dialog.test.tsx::shows the sole repository and names agents that need models`,
`::selects one repository and closes the search`).

42. The New dialog on Goal has a workflow picker over the catalog, defaulted to
    the first picked repository's `default_workflow`, and sends `workflow` in
    place of a landing, or nothing where none is picked; it has no landing
    select. The repository dialog requires a default workflow — refusing to
    register or save without one picked — and has no default landing select.
43. A session of seat `agent` is named by the column its agent staffs: its
    badge on the sessions screen, the attention list and the palette. The
    sessions screen's seat filter offers the seat.
44. The task panel's sessions table names each row by the title of its
    agent's workflow step, found through the task's own `agents` and the
    goal's own `steps` rather than a daemon call: the staffed agent of
    `task_agent_id`, its `step`, and that step's `title` — the id itself
    where the workflow no longer names one. A row with no staffed agent
    shows no step. The **Task workflow** table of the pull request panel names
    its rows the same way, from the task and the goal on the host of the row.
    A Skeleton stands in for the step while they load. The step id of the
    session stands where the task cannot be read. The Sessions screen takes the column from the `step` of the
    session row (012), and its title from the goal, else from the loaded row
    of the task. The id of the column stands where neither is loaded. The
    title of a task is on its loaded row, else on the session row. A session
    that an event added has no title, so its task is read from
    `GET /v1/tasks/{id}`, and the task chip of the filters is read there too.
45. The task panel's History tab renders each transition's reason as
    Markdown, through the same renderer as descriptions, so a
    reason an agent wrote with lists, code or links reads as it does
    everywhere else.
45a. The task panel opens on an execution summary above the technical facts:
    a card with a headline beside the status dot, a muted detail line, and
    one row for each stall, session and dependency it names. It is built
    from recorded state alone: the status and step, the failure or
    cancel reason, the stalled flag, each unfinished dependency named by
    title and status in text and linked to its task, and each live session
    with an attention reason, linked to that session. A task with no
    recorded blocker says its cause is unknown; the summary never infers
    one from silence or elapsed time. Branch, worktree, tokens and the
    other identifiers stay in the facts below it
    (`ui/src/features/tasks/task-panel.test.tsx::explains a pending task by
    the dependencies it waits for`, `::says the cause is unknown for a
    pending task with nothing recorded`, `::does not claim a blocker while a
    dependency's status is unresolved`, `::lists unfinished dependencies of
    a failed task with its reason`, `::links a live session that waits for
    permission`). A dependency whose status has not loaded is not a
    blocker, and unfinished dependencies show in every non-finished status.
45b. The task panel's History tab lists the most recent transition first.
    The daemon sends transitions oldest first, and the tab reverses them.
45c. The History tab draws each reason in a box of its own, at the size of
    body text, with its headings at that size too. The newest reason shows
    whole. An older reason of more than one line shows its first line and a
    "Show the full report" button, with `aria-expanded`, that opens the
    rest. The actor and the time stay on the row of the move.
45d. The History tab marks a move to an earlier column of the workflow
    "Sent back", with a warning dot. A status change inside one column
    names the new status after the column, not the column again.
46. The packaged webview has a content security policy that permits scripts,
    styles, fonts and images from the app, plus `blob:` URLs and images from
    the ACP registry's CDN (`https://cdn.agentclientprotocol.com`) alone — no
    arbitrary remote image hosts, so untrusted Markdown cannot load external
    images, while externally configured agent icons fetch through the daemon's
    `GET /v1/acp-agents/{id}/icon` proxy and render as revoked-on-unmount
    `blob:` URLs. It permits HTTP, HTTPS, WebSocket
    and secure WebSocket connections because the user selects the daemon's
    host. It permits Tauri IPC connections through `ipc:` and
    `http://ipc.localhost`, so bundled plugins can work. It permits a frame
    from the app itself (`frame-src 'self'`), which is what lets the Dashboards
    screen's iframe (rule 37) open at all. It permits no objects, bases,
    embedded ancestors or evaluated script.
46a. A file dropped where nothing takes it does not open in the webview
    (`ui/src/hooks/use-ignore-file-drops.test.tsx::keeps the webview from opening a dropped file, and leaves a dragged text alone`).
47. A click on an external `<a>`, anywhere in the app, opens it in the
    system's default browser instead of the webview, which otherwise ignores
    `target="_blank"` and has no opener wired in. The handler permits only
    `http:`, `https:` and `mailto:` anchors; it stops every other scheme. It
    opens the target directly, with no confirmation. A link in the console's markdown is such an anchor. An in-app
    link, whose href resolves onto the app's own origin, is left alone.
    Outside Tauri — the Vite dev server, and every test — the handler does
    nothing and a plain browser's own link behavior applies.
48. While a goal is planning and has an orchestrator, its panel shows a
    planning guide between the facts and the tabs. The guide words only what
    the newest orchestrator session records: a `waiting_input` or `waiting_permission`
    reason (waiting for you) whatever the status, else `starting`, `running`
    (working), plain `idle`, or ended. A failed read shows unavailable even
    over cached sessions. With no session recorded, or while the
    sessions are loading or unreadable, it states that and claims no progress.
    The Open orchestrator conversation button appears only with a session and
    opens it over the panel as the Sessions tab does. The Open plan button is
    beside it, and opens the same session on its Plan tab (046). The guide
    creates no task. New task shows only on an active goal, in the header, in the
    empty task list and in the command palette: a goal in planning takes its
    tasks from the plan document (003, rule 11).

49. Goal title search stays in the URL as `q` beside status.

50. The request panel shows the menu More pull request actions on an open request (029 rule 8, rule 149).
    It offers **Start review** when no review runs, and **Stop review** with **New review turn** while one runs.
    The babysit actions are the rule of 032 rules 16 and 17.
    One Skeleton stands for the menu until each host answers. While an action runs, the menu trigger has a mark.
    **New review turn** calls the round route and shows the daemon's refusal text.
    Proof: `ui/src/features/pull-requests/pull-request-panel.test.tsx::asks for another review round and shows the daemon refusal`.
    Proof: `pull-request-panel.test.tsx::puts each action in the menu, and none as an icon, when %s` and `…::offers neither start action on a %s PR`.

51. The app reads every host of the settings daemon's `GET /v1/hosts` (037).
    `local` is the settings daemon, at the settings base URL. A named host is
    reached at its endpoint only when the endpoint is `http://` or `https://`
    and its `status` is `ready`; any other host is listed as unreachable with
    its `error`. `host_updated` patches its row. The picker and the logs
    host select show only while the daemon lists a
    named host; a named host that is down counts as listed.
52. The Hosts screen, at `#/hosts` and titled "Hosts", lists each host's `name`,
    `kind`, `status`, `endpoint` and `error`, the facts `ariadne host ls`
    prints, live through `host_updated`. The table stays visible with only `local`.
    Each named host's row menu offers **Reconnect** in each status. It sends
    `POST /v1/hosts/{name}/reconnect` to the settings daemon and is disabled
    while the request runs. A request that fails shows its error in a toast.
    The row shows each new status through `host_updated`. Rule 52c holds
    the columns.
    The menu's **Sync now** sends `POST /v1/hosts/{name}/sync`, with no body,
    to the settings daemon, which starts a full sync (037). The menu trigger
    shows progress and the item is disabled while the request runs. A request
    that fails shows its error in a toast. While the host's status is anything
    other than `ready`, the item is disabled and says "Sync now needs a
    ready host." with the status. **View logs** opens the daemon logs drawer
    (rule 71) with the row's host picked, including `local`.
    Every row action is in view in the narrowest window.
    The screen reads the hosts of `local` only, so the host picker
    does not change it. The settings dialog has no Hosts section.
    Its page header has one "Add machine" action, which opens the dialog of
    rule 52a. Each row has an Edit action. For a named host
    the dialog has endpoint, remote, colour and icon, with the name read-only.
    For `local` it has colour and icon, with no name field. Its submit sends `PATCH /v1/hosts/{name}` with
    the changed fields only, and an emptied remote is `null`. The colour field
    offers "Default" and the eight colours of `HOST_COLORS` as swatches, and
    "Default" sends `null`, on add as on edit. Each named host's row has a Remove action, which
    asks for confirmation, says that the daemon on the host keeps running, and
    sends `DELETE /v1/hosts/{name}`; `local` has none. A dialog shows a 400 or
    409 at its field when the message names one, and otherwise in the dialog;
    a 409 that names no field shows in the dialog.
    A failed removal shows its error in a toast. A submit button is disabled
    while its request runs. The table follows `host_updated` and
    `host_deleted` with no reload.
    (`ui/src/features/hosts/host-edit.test.tsx::adds a host with name, address, colour and an Advanced remote socket, and shows its row through host_updated`,
    `::offers Default and the eight colours as swatches`,
    `::sends only the changed fields of a named host, an emptied remote as null and Default as null`,
    `::edits the colour and clears the icon of local`,
    `::sends color null when a new host keeps the Default colour`,
    `::shows a refusal at the field it names, and any other in the dialog`,
    `::disables the submit button while its request runs`,
    `::removes a named host after a confirmation that says the far daemon keeps running`,
    `::shows the error of a failed removal in a toast`).
    (`ui/src/features/hosts/hosts-page.test.tsx::titles the screen Hosts and opens the machine dialog from its Add machine action`,
    `::shows the hosts of local whatever the host picker selects`,
    `::shows the agents that a host is blocked on, failed to install or cannot take`,
    `ui/src/components/settings-dialog.test.tsx::has no Hosts section`).
    The sidebar lists Hosts after Agents, and the chord `g h` opens it
    (`ui/src/components/app-shell.test.tsx`,
    `ui/src/hooks/use-global-shortcuts.test.tsx::opens the Hosts screen on G then H`,
    `ui/src/components/keyboard-shortcuts-dialog.test.tsx::lists every chord, screen by screen`).
52a. "Add machine" is one step-by-step form dialog (`FormDialog`, `Field`).
    Its first step asks for the method: "Install Ariadne on a machine through
    SSH" or "Connect to a daemon that already runs", each with one line that
    says when to use it. Every step has Back, Cancel and its submit. A
    disabled submit shows its reason above the buttons. The dialog says "this
    machine" and "the new machine", and never "worker", "source daemon
    machine" or "settings daemon". An "Advanced" section holds each input that
    a default replaces.
    - The connect method asks for the name, the address and the colour, with
      the remote socket under "Advanced". Its submit sends `POST /v1/hosts` to
      `local`, as rule 52 states.
    - The install method has the steps Connect, Select, Review and Install,
      and a step bar shows the position. Connect asks for the name and the
      SSH address, and says that Ariadne uses the SSH keys of this machine and
      never asks for a password. Next sends
      `POST /v1/hosts/{name}/setup/inspect` (spec 037, rule 75).
    - Select shows the Ariadne programs that inspection reports as one line:
      the method and the version. "Advanced" holds the remote socket, the two
      program paths and the release inputs. The request has a `source` only
      when the user fills them. Select lists each agent of the inspection and
      GitHub CLI with a checkbox and its group: Ariadne installs it, it is
      already on the new machine, or the user installs it by hand with the
      command shown. For an agent, the group is about what the agent needs
      (043, rule 62): setup installs no agent, and the text says that the sync
      does. The
      agents that run on this machine, GitHub CLI and every registered
      repository start selected. Each repository has a destination that starts
      as `~/workspace/<name>`. Each sign-in that the selection needs offers
      "Sign in on the new machine", the default with its command, and "Copy
      from this machine", disabled where inspection does not permit a copy.
      Next sends `POST /v1/hosts/{name}/setup/review`.
    - Review shows the plan under "Ariadne installs", "Already on the
      machine" and "You install by hand", and names each sign-in that setup
      copies. Back keeps every input. Select reviews again on each Next, so
      Install sends the request that was reviewed: `POST /v1/hosts/{name}/setup`.
    - Install is `SetupProgress` (`features/hosts/setup-progress.tsx`), which
      takes a setup name. It polls `GET /v1/hosts/{name}/setup` while the setup
      is `pending` or `running`, and shows each step by its title. A step that
      needs manual work shows its reason, its command with a copy control, and
      "Check again", which sends `POST /v1/hosts/{name}/setup/resume`. A
      stopped setup also shows "Skip" beside the manual instructions of each
      failed step that the daemon lets the user skip (037, rule 49). Skip sends
      `POST /v1/hosts/{name}/setup/steps/{step}/skip`. A skipped step shows
      "Skipped" and its manual instructions, with no "Check again" and no
      "Skip". When no step that is not skipped needs manual work, "Continue
      setup" (or "Continue update") resumes, and setup goes on past the skipped
      steps. The dialog closes during Install with no question, and the setup
      continues in the daemon.
    (`ui/src/features/hosts/add-machine.test.tsx::replaces Add host and Set up worker with one Add machine action that asks for the method`,
    `::asks Connect for the name and the SSH address alone, says why Next waits, and inspects`,
    `::shows the programs as one line and selects available agents, GitHub CLI and every repository`,
    `::asks one sign-in choice per needed sign-in, and copies only where inspection permits it`,
    `::sends a source only when the Advanced inputs name the programs, and says why Next waits`,
    `::reviews the plan in three groups, keeps the inputs on Back, and reviews a changed selection again`,
    `::closes during the installation with no question, and the setup continues in the daemon`,
    `ui/src/features/hosts/host-edit.test.tsx::shows a refusal at the field it names, and any other in the dialog`,
    `ui/src/features/hosts/setup-progress.test.tsx::shows each step by its title, and a manual action with its reason, its command and a copy control`,
    `::resumes the setup from Check again and shows the progress it answers with`,
    `::offers Skip beside the manual work of a failed tool, shows it skipped, and continues the setup past it`,
    `::offers no Skip for a failed step of Ariadne itself or of Git`).
52b. Each host row can carry the actions of its machine, and no action asks
    for a typed name. The table reads `GET /v1/host-setups` every second while
    an operation is `pending` or `running`, so it stays current with no manual
    reload. The page header has no "Update worker" button.
    - Each saved setup or update that is not complete has its own row, with
      its name and its state, also where a host of that name has a row. The
      "Continue setup" of a setup opens the Install step of "Add machine" for
      it, with live progress and the manual actions. The row of an update says
      "Continue update" instead, and opens the update dialog on its progress. "Discard setup" appears for a setup
      whose state is `incomplete` or `failed`, and never for an update, which
      the daemon keeps (037, rule 80). It asks first, says that files on the
      remote machine stay, and sends `DELETE /v1/hosts/{name}/setup`. A setup
      that starts from "Add machine" refreshes the list, so its row appears
      and the poll starts.
    - A host with a complete saved setup has "Update". Its dialog is the form
      dialog of "Add machine", and its title names the machine. It has no name
      and no SSH input. It has two independent selections. "Ariadne programs"
      is selected and updates to the version of this machine (`source` is
      `{ "kind": "daemon" }`); "Advanced" holds the two program paths and the
      release inputs. "Agents and tools" lists each agent that is
      installed or configured on this machine by name and GitHub CLI, and the
      saved selection of the setup starts selected. The update prepares the
      machine for each selected agent (043, rules 62 and 64). A request
      with no program selection has no `source`. The dialog says that the
      update waits for running tasks, then shows live progress with the step
      titles and the manual actions through `SetupProgress`. A failed update
      goes back to the selections with Back, and Update sends the request
      again. The words "worker", "source daemon machine" and "settings
      daemon" do not appear on the screen.
    (`ui/src/features/hosts/host-setups.test.tsx::shows a row for each saved setup that is not complete, with its state and Continue and Discard actions`,
    `::offers no Discard setup while the setup runs`,
    `::opens the Install step of the setup from Continue setup`,
    `::discards a stopped setup after a confirmation that says the remote files stay`,
    `::updates a machine with no name or SSH input, the programs of this machine and the saved tools selected`,
    `::sends tools alone when the programs are not selected, and says why it waits when nothing is`,
    `::lets a failed update change its selections and try again`,
    `::reads the saved setups again every second while an operation runs, and stops when it ends`,
    `ui/src/features/hosts/add-machine.test.tsx::shows the row of a setup that starts while the saved setups list was empty`).
52c. The Hosts table has the columns Host, State, Load, Daemon and Problem,
    and the row menu. Its facts are the pills of the Forge pull request table
    (026): a tint, an icon and a word (`FactPill`). The accessible name and the
    hint of each pill state its fact and its value, such as `Status: ready`.
    - Host shows the icon and the name of the host. Below them it shows the
      kind and the endpoint as muted text. A long name or endpoint wraps.
    - State shows a Status pill for each host (`hostStatus`): "ready",
      "connecting" or "down" from the host's status, and "not reachable" for a
      `ready` host that the app cannot reach. Each has its own tint and icon.
    - While the host is held, State shows a red Held pill. Its hint and its
      accessible name give the reason, such as `Hold: Held, memory 92 %`.
    - State shows a Sync pill for each named host (`HostSyncPill`), with the
      states, the icons and the colours of the state line of rule 55. It shows
      the state word alone: "In sync", "Warnings", "Syncing", "Restart
      pending", "Waiting for host", "Not reachable" or "Sync failed". Its hint
      adds the time of the last sync, the count of warnings and of problems,
      and the retry countdown, which stays current while the hint is open.
      The row of `local` and the row of a saved setup have no Sync pill.
    - Load holds the meters of rule 119.
    - Daemon shows the version and the uptime of each reachable host, from the
      last heartbeat of the app's stream to it. It shows "-" before one arrives
      and for a host the app cannot reach (rule 78).
    - Problem shows the whole error as wrapped text: the reason why the app
      cannot reach the host, else `error`, else `sync.error`, which is the last
      failure of the sync or its warnings. So it names each agent that a host
      is blocked on or failed to install (043, rule 59). A host with no error
      shows a muted "-".
    - The row of a saved setup or update shows its state as a pill, such as
      "Setup failed", its SSH target below its name, and the error of its
      failed step in Problem.
    - From 60rem of table the columns lie side by side. Below 60rem the table
      folds as the Forge tables do: it shows no headings, each row stacks its
      cells in the order of the columns, and a word stands before each pill,
      before the meters and before the daemon facts. Problem shares its line
      with the row menu, which ends the row. A row with no error has no Problem
      line, and its Daemon line holds the menu. The folded table does not
      scroll sideways and cuts no content, down to 33.9rem.
    (`ui/src/features/hosts/hosts-page.test.tsx::lists every host with its name, kind, status, endpoint and error, live through host_updated`,
    `::shows a Status pill for each host, each state with its own tint and icon`,
    `::shows the sync state of each named host as a pill with the state word alone, and none for local`,
    `::adds the last sync, the counts and a current retry countdown to the hint of the Sync pill`,
    `ui/src/features/hosts/host-load.test.tsx::shows a red Held pill with the reason of a held host in its name and its hint, and none otherwise`,
    `ui/src/features/hosts/host-setups.test.tsx::shows a row for each saved setup that is not complete, with its state and Continue and Discard actions`,
    in Chromium and WebKit,
    `ui/src/features/hosts/hosts-page.browser.test.tsx::fits the columns side by side in 960 pixels, with the longest values`,
    `::fits the columns side by side in 1300 pixels, with the longest values`,
    `::folds each host row at the narrowest window, in the light theme, with a word before each fact and nothing scrolled or cut`,
    `::folds each host row at the narrowest window, in the dark theme, with a word before each fact and nothing scrolled or cut`,
    `::folds each host row at the narrowest board, in the light theme, with a word before each fact and nothing scrolled or cut`,
    `::folds each host row at the narrowest board, in the dark theme, with a word before each fact and nothing scrolled or cut`,
    `::folds each host row at one pixel under 60rem, in the light theme, with a word before each fact and nothing scrolled or cut`,
    `::folds each host row at one pixel under 60rem, in the dark theme, with a word before each fact and nothing scrolled or cut`).
53. `api(host)` is one host's typed client, and `eventStreamUrl(host, filters)`
    builds its stream URL. The app opens one domain stream per reachable host,
    and each event patches and invalidates the keys of the host it came from.
    A gap in one host's stream invalidates that host's keys alone. A host
    that came up or moved since the last hosts list is read again whole, so a
    `host_updated` missed while `local`'s stream was down leaves nothing
    stale. `session_created` and `session_updated` patch the row into every
    cached sessions list it belongs in, newest activity first, and refetch
    none of them. A list whose read is still under way is refetched instead.
    `task_updated` writes the short row of the task into each cached task list
    whose `goal`, `status` and `live` filters hold it, newest first, on the loaded page
    its id belongs to, and takes it out of each one whose filter it left. The
    `total` of the list moves with it. A task older than the last loaded page
    is not added while a page is left: its page brings it. The event reads no
    task list for that. A `goal_updated` of a completed or cancelled goal reads
    the `live` lists again, since they leave out its tasks. A later
    `task_updated` of a task of that goal does not put the task back there. A
    list in a read, or marked stale, is read again instead. A read that a screen waits for is not
    cancelled: it lands, and one more read follows it for all the events that
    arrived in it. The
    connection banner and status stay about `local`; a named host's state is
    its row in the host picker.
54. Every query key starts with its host: `[host, entity, "list" | "detail",
    ...]`, and `qk.<entity>.lists(host)` invalidates one host's lists.
55. The Display section of Settings (rule 81) has a host picker, shown only
    with a named host. The header has none. The picker is a drop down
    of All hosts, `local`, and each named host. A click on a row picks the
    host. The pick is `hostFilter` in the settings store and persists. A pick
    the daemon no longer lists reads as All hosts in every host control. All
    hosts reads every reachable host; `useHostFilter()` returns the selected
    names. A host the app cannot reach reads "Not reachable" with its reason,
    whatever its own status says, so a host with a socket path never reads as
    ready. The Hosts table keeps that promise in its Status pill (rule 52c).
    - Each host row shows its name, its pressure dot and "Held" badge, one state line, the
      reason of a host the app cannot reach, the app's stream note, and the
      load line and held note of the "Host load" rules. The state line
      (`HostSyncState`, `ui/src/components/host-sync-state.tsx`) is one of:
      `Source of settings` (`local`), `In sync · 2 min ago` (from
      `sync.last_in_sync_at`), `In sync · 1 warning`, `Syncing…`,
      `Sync failed · 3 problems · next retry in 40 s` (the failures of
      `sync.problems` and `sync.next_retry_at`), `Not reachable`,
      `Restart pending` and `Waiting for host` (a pending sync of a host the
      app cannot reach). A failed sync wins over the reach. Each state has
      one colour and one icon: muted, green, blue, amber or red, and the
      icon beside the words, so no state depends on its colour alone. A
      healthy state draws its words muted; an amber or red one draws them in
      its colour. The words are in the row's accessible name.
    - While the app's stream to a reachable host is not connected, the row
      also shows "Stream" and the stream's state, with an icon, in the form
      of the state line.
    - A row with problems (`sync.problems`, `missing_repositories`,
      `skipped_agents` or `skipped_permissions`) has a control that opens and
      closes its problem list in place and picks nothing. A host in state
      `failed` starts open; each other host starts closed, at each opening of
      the drop down. The list shows the time of the last `in_sync` state,
      then the groups Failures, Warnings, Missing repositories, Skipped agents
      and Skipped permissions, in that order, each with its count. An empty
      group does not show. Each failure and warning shows its item, its
      message, its relative time and its attempt count, and has a copy
      control that copies `<item>: <message>` and keeps the drop down open. A
      missing repository shows its forge name. A skipped agent shows its id
      and its command, and the instruction to install the command on the
      host.
    - The drop down is at most 26rem wide and stays in the window. A long
      message wraps and does not widen it. The rows scroll inside it, under a
      footer link, "Manage hosts", that closes Settings and opens the Hosts page. It has no
      reconnect button and no other management action.
    - The trigger shows the picked host, the state icon of a picked named
      host, and a count: the named hosts with failures (a `failed` sync, or
      a problem of kind `failure` in any state) in red, or with none, the
      named hosts with a warning or a sync that is not `in_sync` in amber.
      Each push makes its host `pending` for a moment (037 rule 24). The
      trigger shows a reachable host's `pending` sync, in the count and in
      the state icon, only once it has lasted three seconds.
      One that keeps a failure shows at once.
      A host the app cannot reach is not counted for that alone. With
      neither, it shows no count.
    - The arrow keys reach each row, each open control, each copy control
      and the footer link. The relative times and the retry countdown stay
      current while the drop down is open.
56. The panel params `?goal=`, `?task=`, `?session=` and `?pr=` have a
    `?host=` beside them for a named host. A link without `?host=` resolves to
    `local`.
57. `useHostLists` runs one list query per selected host. It returns the rows
    tagged with `host`, the host each was read from, and one error per host
    that failed.
57a. The host filter selects the host where a task or session runs, not the
    daemon that lists it. The goals board and the sessions screen read every
    reachable host, each goal from its own daemon, and show a row when its run
    host is in the selection. A daemon names the run host of a row it lists
    by `host_daemon_id` (`TaskDto.host_daemon_id`, `SessionDto.host_daemon_id`):
    its own id for work it runs, and the worker's id for a far task or session.
    The app maps that id to the configured host whose `daemon_id`
    (`/v1/remote-tasks/protocol`) is equal (`resolveRunHost`). It reads no
    `host` name and no address to place a row.
    - With "malvarez" picked, the board shows the tasks that run on malvarez,
      under the goal that lives on `local` too, and the sessions screen shows
      the sessions that run there.
    - With "local" picked, both show only what runs on this machine.
    - Work whose `host_daemon_id` is absent or matches no configured host runs
      on the "unknown host". It shows, with that label, only under All, even
      when only `local` is configured. No named pick shows it.
    - A goal shows when it lives on a selected host or a task of it runs on
      one.
    - The board shows a far task once, as its goal's daemon lists it, and no
      worker copy beside it, under every pick. A worker copy stays only where
      its source daemon is not a configured host (rule 40a).
    - A session of a far task has the id `far~TASK~SESSION` on its goal's
      daemon. The sessions screen names the host it runs on, and opens it on
      the daemon that lists it. The task panel's Sessions tab lists those
      sessions, ended ones too, and each opens.
    Tests: `ui/src/features/goals/hosts.test.tsx::reads each goal from its own daemon, and shows under a pick the tasks that run on it`,
    `::shows under the local pick only the tasks that run on this machine`,
    `::shows work of an unknown host only under All, with the label unknown host`,
    `::shows a far task once under every pick, with no worker copy beside its source`,
    `::shows only the picked host's goals and tasks, and names no host on them`,
    `ui/src/api/run-host.test.ts::names the configured host that holds the daemon id of a row`,
    `::labels a row whose daemon id no configured host holds as an unknown host`,
    `ui/src/features/goals/goal-board.test.tsx::names the host that holds the daemon id of a goal-less task, not the host that lists it`,
    `::labels unresolved work as an unknown host on a row even with only local configured`,
    `::labels a far task on its row by the host that holds its daemon id, not its execution owner`,
    `::labels a far task of an unconfigured worker as an unknown host on its row`,
    `ui/src/features/sessions/hosts.test.tsx::shows under a pick the sessions that run on it, those of a goal on local included`,
    `::shows under the local pick only the sessions that run on this machine`,
    `::shows a session of an unknown host only under All, with the label unknown host`,
    `::labels a session of an unknown host even with only local configured`,
    `::names the host a far session runs on, and opens it on the goal's daemon`,
    `ui/src/features/tasks/hosts.test.tsx::lists the sessions of a far task, ended ones too, and opens a live one on the goal's daemon`,
    `::opens an ended session of a far task on the goal's daemon`.
57b. The app reads each task list in pages of 200 short rows (012), newest
    task first. A screen starts with one page of each list it shows. The goals
    board and the task list of a goal panel load the next page when the reader
    scrolls to the end, or presses "Load more tasks" there. One scroll or one
    press loads one page of each host that has more, and a list that opens
    with its end in view loads none on its own. A press during a read of the
    list says "Loading more tasks…", and its page follows that read. A change
    of view drops a press that still waits.
    - The Active view reads the `live` tasks alone (012). So "Load more tasks"
      never stands there for the tasks of ended goals, which that view hides,
      and an old task of an active goal is on the first pages. The other
      views read every task. A host with an older Ariadne does not know
      `live`, and lists every task.
    - While a host has more pages, the board says only what it knows. The
      badge of the heading reads "N loaded". A goal of that host shows no
      finished count: its folded line and its tooltip read "N tasks loaded".
      A goal with no loaded task says "Tasks are not loaded", and one whose
      loaded tasks Active hides says "No active tasks loaded". The board shows
      its empty state only with no page left.
    - The Tasks tab of a goal panel shows the `total` of the page.
    - A view that needs every task reads every page: the palette once a search
      is typed, which says "Searching…" until then, and the dependencies of
      the task form. A host that fails does not stop the pages of the others.
    - A host with an older Ariadne answers one bare list of whole tasks. The
      app reads it as one page with nothing after it.
    - The row that the app builds from a task event has the fields of the
      daemon's row, the `agent` of a task with no workflow too.
58. The goals board merges the goals and tasks of the selected hosts by rule
    57a, and each task row names its host by rule 74. A goal of a host whose tasks did not load, or
    have not loaded yet, says "Tasks are not loaded" and never "No tasks", on
    the line of a folded goal too, and shows no finished count. Under `State`
    and `None` (rule 143), a board with no task to show says the same while the
    read of a host failed or is pending. The board also follows rule 80. A goal's panel
    opens on its host, with its tasks and orchestrator sessions read there. A
    goal lives on one host. The New dialog on Goal (rule 146) reads the
    repositories, workflows and models of its host, and rule 148 says which host
    it opens on. A host change reloads them for the new host, keeps the picked
    repositories and clears the workflow (rule 79). The dialog shows no sync
    warning (rule 79). The host list of a goal shows an unreachable host as a
    disabled row with its reason. That of a session or a task shows the ready
    hosts alone (rule 87). Tests in `ui/src/features/new/new-dialog-hosts.test.tsx`:
    “opens a goal on the host pick, and reads that host only”, “opens on
    local under All”, “opens a %s on local where the picked host cannot be
    reached”, “lists an unreachable host for a goal as a disabled row with its
    reason”, “offers the ready hosts alone to a task”, “clears the model and the
    effort when the host changes, in each agent row”, “creates on a picked host
    whose sync failed, with no warning”.
59. The attention strip, its count in the shell and in the window title, and its
    toasts read every reachable host for each host pick, and merge their items.
    Each row names its host whenever a named host is listed, under any pick;
    rule 74's no-host row under one pick does not apply to it. A toast names its item's
    host, `local` included, whenever a named host is listed. A form question
    (rule 22f), of any shape, is answered in the row too, with the console's form
    card, which posts to that host's
    `POST /v1/sessions/{id}/questions/{question_id}/answer`. The row reads the
    session's questions again for each move of the host's attention list, so a
    new question shows its controls with no reload. A
    row of a session that waits for a permission (031, rule 11a) shows the
    oldest pending permission of that session, read from
    `GET /v1/sessions/{id}/trajectory` on the host of the item: the tool, its
    subject, the question and one button for each option, and the subagent
    that asked. A click posts the option id as `text` to that host's
    `POST /v1/sessions/{id}/console/input`. Every button is disabled while the
    post runs, in every view of that permission, and a failed post shows its error and permits a new attempt. A permission whose answer the daemon accepted stays disabled in every view until the trajectory shows another pending permission, even when the list refresh fails
    (`ui/src/features/goals/attention-permissions.test.tsx::disables every option while the post runs`,
    `ui/src/features/goals/attention-permissions.test.tsx::disables the buttons of every view of the permission while one view posts`,
    `ui/src/features/goals/attention-permissions.test.tsx::shows a failed post and permits a new attempt`,
    `ui/src/features/goals/attention-permissions.test.tsx::keeps an answered permission disabled when the attention list refresh fails`). A session with no
    pending permission shows no button and keeps the console link. The
    trajectory is read again after each change of the host's attention list.
    The board, the popover and the drawer show the same buttons
    (`ui/src/features/goals/attention-permissions.test.tsx::draws the same buttons in the popover and in the drawer`). Attention
    items, their loading state and their errors come from each host's
    `GET /v1/attention` alone. They read no goal, task or session list, so a
    screen that shows no task list reads none
    (`ui/src/components/app-shell.test.tsx::reads no task, goal or session list on a screen that shows none`).
    Retry reads again each attention list that failed or is incomplete
    (`ui/src/features/goals/attention-header.test.tsx::shows a failed attention read with a Retry that reads it again`,
    `::reads an incomplete attention list again on Retry`). An attention
    error of one host follows rule 75: it names that host and has Retry; the items of the other
    hosts stay and their toasts continue. The first answer of a host raises no
    toast, also for a host that answers late, becomes listed, or comes back: a
    returning host's cache is not an answer, so what it raised while away is
    not announced.
60. The task panel (facts, steps, diff, sessions, history) reads and
    writes through `api(host)` for the `?host=` of its route. Retry, cancel and
    update post to that host. The task dialog writes to the host of its goal,
    and its model pin pickers read that host. A task card of a named host
    links to its panel on that host.
61. The sessions screen merges the sessions of the selected hosts with
    `useHostLists`, by rule 57a. Each row names its host by rule 74. The status and seat
    chips apply to every selected host. The goal chip and the task chip each
    keep the host of their id, in `?goal_host=` and `?task_host=` and in the
    remembered pick, and `local` when it is absent. A chip applies while
    its host is read, even under a pick of a worker host, since the daemon of
    a goal lists the sessions of its far tasks. Only that daemon is asked with
    the id, and the screen shows no session another daemon lists. While its
    host is not read, the screen shows no chip and does not narrow the list,
    and the pick stays for when its host is read again. Clear filters removes the goal chip and the task chip too. The
    screen also follows rule 80.
    The Agent filter lists the agents of each selected host.
62. The session panel and the console open their streams on the session's
    host. `console-view-state.ts` keys its state by host and session. `local`
    adds its daemon address to the key, so each daemon keeps its own state; a
    named host does not, so its draft, scroll position, view, folds and failed
    sends stay when its address changes. While the host is not reachable, the
    console opens no stream and its status line gives the reason of the host.
    Console input, cancel and answers post to the session's host. A
    switch of a session's model lists the models of that host. A goal panel's
    Sessions tab opens sessions of a named host the same way.
63. Every attention target opens its item on its host. An item about the agents
    of a named host opens `/agents?host=<name>`; when that host is outside the
    pick, following the link also sets the pick to All hosts.
64. The command palette searches the goal, task and session lists of every
    reachable host for each host pick, and the skill list of `local`. It reads
    the pages of the task lists by rule 57b. Each row
    carries its host, names it whenever a named host is listed, under any pick
    (not rule 74's no-host row under one pick), and opens on it. "Open console" and "Open web console"
    act on the open goal, task or session. "Open console" calls the desktop app's `open_console`
    with `host` set to NAME, or null for `local`. "New task in this goal" is
    offered for the open goal, read on the host of its `?host=` under any pick.
65. The skills, workflows, learned permissions, AI permission, agents and
    repositories screens write `local`, and the host picker does not change
    where they write. While a named host is listed, each says in one note that
    it reads and writes settings through the settings daemon, and that Ariadne pushes them
    to the other hosts. None of them shows the sync state or a sync problem of a
    host: the host picker's drop down (rule 55) and the Hosts table (rule 52c) do.
    With only `local` listed, no screen shows the note. A skeleton stands for
    it while the hosts load
    (`ui/src/components/local-note.test.tsx::says it shows and writes local, and shows no sync of the named hosts`,
    `::shows no note with only local listed`,
    `ui/src/hooks/hosts-loading.test.tsx::keeps the %s screen unresolved while hosts load`).
66. The AI tab shows a card per host, read from that host's
    `GET /v1/permissions/ai`. A named host's card shows its own state line,
    gateway and model, because each host asks the gateway itself. The switch,
    the selects, the thresholds and the test panel are `local`'s card only,
    and `local` syncs them (037, rule 28). A host the app cannot reach shows
    its reason in place of the card, with no skeleton
    (`ui/src/features/permissions/permissions-hosts.test.tsx::shows each
    host's own state and choice, with the settings on local's card alone`,
    `ui/src/features/unreachable-hosts.test.tsx::shows the reason of an
    unreachable host on the AI tab, with no skeleton`).
67. The repositories table has a Hosts column. For each named host it shows one
    tinted pill, in a row that wraps: an icon and a word for the state, then the
    host's icon. The states are Checkout (a check), No checkout (a cross), No
    forge to match by (a broken link) and Not known yet (a dash). A host whose
    `sync.last_in_sync_at` is null never synced, so each of its pills is Not
    known yet. For each other host the state comes from
    `sync.missing_repositories` alone. A repository with no forge is always in
    the host's `missing_repositories`, since a checkout is matched by forge; its
    pill reads No forge to match by, not No checkout. The hint and the
    accessible name of a pill are `<host>: <state>`. The column does not
    read `sync.state`. It shows no sync state, no pending style and no sync
    error. With only `local` listed the table has no Hosts column, and a
    skeleton shows while the hosts load. The forge tunnel switch is `local`'s
    (`ui/src/features/repositories/repositories-page.test.tsx::says which hosts hold a checkout of each repository and which lack one`,
    `::marks each repository of a host that never synced as not known yet, with a dash`,
    `::marks a checkout of a host whose sync is pending with no pending style`,
    `::says a repository with no forge has none to match a checkout by, not that it has no checkout`,
    `::shows each host state as a tinted pill with its own icon and word`,
    `::has no Hosts column when only local is listed`,
    `::shows a skeleton in the Hosts column while the hosts load`).
67a. The repositories table keeps the columns Repository, Forge, Setup, Hosts
    and Description (025 rule 15 holds the cells of the first three). Its facts
    are the pills of the Forge pull request table (026): a tint, an icon and a
    word. The accessible name and the hint of each pill state its fact and its
    value, such as `Permission mode: Learn`. From 60rem of table the columns lie
    side by side, and a long path, forge name or workflow name is cut short.
    Below 60rem the table folds as the Forge tables do: it shows no headings,
    each row stacks its cells in the order of the columns, and a word stands
    before each pill, or before the pills of the hosts. The description shares
    its line with the row menu, which ends the row. The folded table does not
    scroll sideways, down to 33.9rem
    (`ui/src/features/repositories/repositories-page.test.tsx::lists what the daemon holds, and says so where a description is missing`,
    `::says the fact and the value of each pill in its hint`,
    `ui/src/features/repositories/repositories-table.browser.test.tsx::fits the columns side by side in 960 pixels, with the longest values`,
    `::fits the columns side by side in 1300 pixels, with the longest values`,
    `::folds each repository row at the narrowest window, in the light theme, with a word before each pill and nothing scrolled or cut`,
    `::folds each repository row at the narrowest window, in the dark theme, with a word before each pill and nothing scrolled or cut`,
    `::folds with no Hosts cell when only local is listed`).
68. The agents screen reads the agents and models of the selected hosts, and
    `local`'s beside them (rule 30). One tab holds one agent id over every
    selected host, with no chip per host. Refresh reprobes every selected host
    and `local`.
    Each host whose agents or models failed to load follows rule 75. The
    screen shows no sync state, no sync problem and no note of a host whose
    flags are not `local`'s yet (rule 65); the ACP status of rule 30a shows
    discovery, not sync.
    While a selected host's models load, the table keeps the rows that arrived
    and appends loading rows, or shows loading rows alone while none has
    arrived, and says "No models" only once every host answered none. If they
    failed and no row is left, the table shows each error with the host name and
    Retry. A tab count waits until every selected host has answered, and the
    count of models turned off, in the Refresh tooltip, until `local` has too. With more than one host
    selected, the flags dialog title and the toast of a flag change name `local`,
    where the write goes. `/agents?host=<name>` picks nothing: the host
    picker selects the hosts.
    Tests in `ui/src/features/agents/agents-hosts.test.tsx`:
    “shows a loading row, not 'No models', while a host's models load”,
    “keeps the rows that arrived and appends a loading row while another host's models load”,
    “says 'No models' once every host answered none”,
    “shows the error of a host's models in the table, with its name and Retry”,
    “counts the models of the agent over the hosts, one for each id, and the models turned off”,
    “makes one tab and one row of an agent and a model two hosts share, with no switcher chips”,
    “reads local beside the picked host, and shows local's rank and switch” and
    “shows only local when a named host goes down”.
69. The Forge tabs merge the pull requests and issues of the selected hosts,
    most recently updated first. A repository filter names one forge
    repository. Each host reads it by its own id for that forge repository; a
    host without it is skipped. Paging, the text filter, the Whose filter and
    the repository filter give each request one time. A host that fails keeps
    its error apart, and the rows of the other hosts stay.
    - A request that many hosts list is one row, matched by its forge
      repository and its number. The row shows the newest forge facts among
      those hosts, and the worst Ariadne result among them. Its Ariadne work
      cell has one link per host for each session on the request (026, rule
      150), each to the session panel on that host. Under rule
      74 each link has its host's icon, and a request with no session
      names no host. A click opens the panel on a host that lists
      the request: one that holds Ariadne work first, then `local`.
    - An issue that many hosts list is one row, with the newest facts among
      them. Under rule 74 it has the icon of each host that lists it. Create goal opens
      the New dialog on Goal, on the picked host if that host has the repository,
      else on `local`, else on the first host that has it. The dialog has the
      repository of that host selected (rule 148).
    - With one selected host, each host's rows show as they come.
    Tests in `ui/src/features/forge/forge-hosts.test.tsx`:
    “shows one row for a request two hosts list, with the newest forge facts”
    proves the match and the facts;
    “names the host of each session link by its dot, its hint and its name”
    proves the host icons;
    “shows the worst Ariadne result among the hosts: %s” proves the result;
    “links the task session of each host that has one, each on its host” proves
    the session links;
    “opens the panel on the host that holds Ariadne work” and
    “opens the panel on local when no host holds Ariadne work” prove the click;
    “sends the filters to every host and lists a request on a later page of
    one host once” proves the filters and paging;
    “keeps the rows of the other host and the error of the host that fails”
    proves the errors;
    “shows one row for an issue two hosts list, with its newest facts” proves
    the issue match;
    “opens Create goal under the pick %j on a host with the repository” proves
    the host and the repository of the New dialog.
    `pull-requests-page.test.tsx` and `issues-page.test.tsx` prove one host.
    A pull request panel opens from the `?pr=` and `?host=` of its row's host.
    It shows the work of every host by rule 76.
    Tests in `ui/src/features/pull-requests/hosts.test.tsx`:
    “links the task on the request host” proves task navigation;
    “reads the selected session on the request host” proves session reads;
    “opens a session from the sessions tab on box” proves session selection;
    “shows one row for the same request on two hosts, with the session link of
    each” proves one row and its session links;
    “shows the panel host label when a named host is listed” proves panel labels.
    Local cases remain in `pull-request-panel.test.tsx` and
    `pull-requests-page.test.tsx`.
70. Start review and Start babysit choose the host in the host column of
    their model picker, with no host select of their own. The column lists
    only the hosts that have the request's repository registered, and starts
    on the panel's host. With one such host, the picker shows no host column.
    The models, the pin and the ask go to the picked host with that host's
    repository id. After the start, the panel opens the
    new session on the chosen host: `?host=` and `?pr=` move to the request on
    that host. While a host reviews the request, the panel offers no Start
    review. While a host or a task keeps it, the panel offers no Start babysit.
    Both starts stay disabled until every reachable host that has the
    repository answered or failed. A start dialog closes, and sends nothing,
    once a host reports the work it would start. Tests: “starts no … while box
    has not answered, and none once box holds the work” and “closes an open …
    dialog once box reports the work”, each for a review, a babysit and a
    babysit by a task, in `hosts.test.tsx`.
    Tests: “opens the new review console on box” and “opens the new babysit
    console on box” in `ui/src/features/pull-requests/hosts.test.tsx`;
    “offers the hosts where the repository is registered in the model picker
    of Start review, the row's host first” and “offers the hosts of the
    repository in the model picker of Start babysit, and sends the start to
    the picked host” prove the column, its default and the host of the models
    and the start; “opens the new session on the host Start review picked, not
    on the panel's host” proves the new session, all in
    `ui/src/features/forge/forge-hosts.test.tsx`;
    “starts and stops a review of a Dependabot request without a review assignment” in `pull-request-panel.test.tsx` proves that
    one host shows no column; “sends New review turn and Stop review to the host that
    reviews, with its repository id”, “sends New babysit turn and Stop babysit to
    the host that keeps, with its repository id” and “links the task that
    keeps the request on the host of the task” in `hosts.test.tsx` for the
    hidden starts. `pull-request-panel.test.tsx` proves local starts.
    Rule 69 gives the host of a goal that starts from an issue.
71. The daemon logs drawer has a host select, shown only with a named host. It
    lists the hosts of the picker, and a host the app cannot reach is a disabled
    option with its reason. It defaults to the picked host when the app can
    reach it, else to `local`, and opens the log stream of that host. The host
    the drawer opened on stays chosen until the user picks another. If it goes
    unreachable, the drawer opens no stream and says why. A "View logs" button
    of the Hosts screen (rule 52) opens the drawer on its row's host instead,
    reachable or not. The footer and the command palette open it as above.
72. The dashboards screen has no host select: it follows the host picker
    (rule 55). It waits for a successful `GET /v1/hosts` before it draws
    the iframe. When the read fails with no earlier answer, it shows the error
    with **Retry** and draws no iframe. It
    queries the picked host when the app can reach it, else All hosts, and
    sends no host the daemon does not list. Each change of the host pick
    changes the host. If the picked host goes unreachable while the iframe is
    open on it, the screen says why, and the iframe keeps its `src` and does not
    reload when the host drops or returns. The
    iframe takes `host=` beside
    `daemon=`, and its Prometheus and Loki datasources use
    `/v1/hosts/{host}/` of the settings daemon, with `all` for the combined
    view. 036 rule 16 says which panels of the shipped dashboard name the
    host.
73. Every other screen reads `local`, and passes `"local"` explicitly.
74. `HostLabel` draws a host icon. The rows of the two Forge tables use
    `HostDot` under the same rule (026, 028). Both put the name in the tooltip
    and accessible label (rule 82). `useRowsShowHost()` and `usePanelShowsHost()`
    (`hooks/use-host-label.ts`) decide where the icon shows:
    - A row shows its host when the pick is All and `GET /v1/hosts` lists a
      named host. A row of `local` then shows its icon.
    - Under one picked host, `local` included, a row shows no host. The
      attention rows, their toasts and the palette rows are not such rows: they
      come from every reachable host under each pick, so they name their host,
      `local` included, whenever a named host is listed, under any pick, as the
      panels do. With only `local` listed, none names a host.
    - The rule reads the listed hosts, not the reachable ones. A host that
      goes down removes no label from the rows that stay.
    - A saved pick that `GET /v1/hosts` no longer lists counts as All.
    - The goal, task and session panels name their host when a named host is
      listed, under any pick. Each one names it by its icon in its heading.
    - With only `local` listed, no row and no panel shows a host.
    The goal panel's menu "Open console" passes the host NAME to `open_console`
    for a goal of a named host.
    (`ui/src/features/goals/goal-board.test.tsx::names the host in each task row of a goal, and none on the goal line`,
    `ui/src/features/forge/forge-hosts.test.tsx::names the host of each session link by its dot, its hint and its name`).
75. An error of a named host names the host and gives its reason; the hint
    "Check the URL in settings" shows only for `local`. A list over many hosts
    (the goals board, the sessions screen and the agents screen) shows one
    warning per host that failed while another host answers, and an error state
    per failed host only when every host failed and no row is left. Each
    warning and error state names its host and gives its reason, and has Retry.
    A host that failed a refresh while its last read is on screen, an empty one
    too, is a warning marked "which may be outdated", never an error state.
    The board's warning for a host whose tasks failed names the host, `local`
    too, and says "may be outdated" only while a last read is on screen.
77. A goal, task and session of a named host keeps its host in what the panel
    shows and links:
    - The task panel and the session panel name their host, as the goal panel
      does (rule 74).
    - For a named host, the error titles of the goal panel, the task panel,
      the session panel, a panel's sessions list and the session activity tab
      end in `on NAME`, and the toast of a goal action (complete, cancel,
      delete) does the same.
    - A dependency row in a task's Execution summary opens the task on the
      host of the panel.
    - "Open console" of a goal on a named host passes the host NAME (rule 74).
    - The request link of a session reads the host of the session. The
      sessions table and the session panel show the request's title and its
      forge link.
78. The app keeps the stream state and the last heartbeat of the stream of
    each named host, from the start of the stream to its stop, in
    `useHostStreamStore`. `local`'s stay in `useStreamStore`, and the
    connection banner stays about `local`. The picker (rule 55) and the Hosts
    table (rule 52) read them, and a host's daemon version and uptime come
    from its heartbeat.
80. The goals board and the sessions screen say which hosts their rows come
    from. With more than one listed host in the selection, each screen shows
    one line, "Not shown", that names each listed host it does not read with
    its `HostLabel` and the reason the settings daemon gives. While one host
    has not answered and a different host has, the screen shows a line "Still
    loading", naming the host that loads with its `HostLabel`. A host that failed has its
    warning by rule 75 and is in neither line.

76. The pull request panel reads the request on its own host, and on each
    reachable host that has the same forge repository, by that host's
    repository id. It shows the work of every host:
    - The header names the host that reviews and the host that babysits, and
      "Kept by" names the host of the task and links its panel on that host.
      The Review task and Babysit task links open the task panel on the host
      of that task.
      `HostLabel` draws each host name, where rule 74 names the panel's host.
    - New review turn and Stop review go to the host that reviews. New babysit turn and
      Stop babysit go to the host that keeps. Each uses that host's repository
      id.
    - The Sessions tab lists the Ariadne sessions and the task workflow
      sessions of every host. Each row names its host by rule 74, as the
      panel does. A session opens on its own host:
      `?host=` and `?pr=` move to the request on that host, so its console,
      input, cancel, answers, resume and switch go there.
    - A host that the panel cannot read shows a warning with its name and its
      reason. The work of the other hosts stays on screen.
    - With `local` alone, the panel reads `local` only and does not change.
    Tests in `ui/src/features/pull-requests/hosts.test.tsx`: “names the host
    that reviews and the task that keeps a request read on another host”,
    “links the task that keeps the request on the host of the task”, “links
    the babysit task on the host that babysits”, “sends New review turn and Stop
    review to the host that reviews, with its repository id”, “sends New
    babysit turn and Stop babysit to the host that keeps, with its repository id”,
    “lists the sessions of every host, each row named by its host, and opens
    one on its host”, and “warns of a host it cannot read, by name and reason,
    and keeps the other hosts' work”. `pull-request-panel.test.tsx` proves the
    panel with `local` alone.

79. The New dialog on Goal sends only what the chosen host has, and says where the
    new goal is. A change of host clears the workflow, the model and the
    effort. It keeps the picked repositories: each becomes the new host's
    checkout of the same forge repository, matched as 037 rule 26 matches. One
    checkout stands for one pick, also for picks made on different hosts. The
    workflow starts again from the first one. A picked repository that the host
    has no checkout of stays in the field, marked, and can be removed. The
    dialog names it and the host under the field, and sends nothing until it
    is removed or the host changes. A repository with no forge matches none on
    another host. The dialog shows no sync warning for the chosen host,
    whatever its sync state, and the goal can be created. The toast after a create on a named host names the host. When the
    pick leaves the new goal's host out, the toast has a "Show all hosts"
    action that sets the pick to All hosts.
    Rule 147 says what opens after the create.

### Connection recovery

82. `HostLabel` and `HostDot` draw the selected Lucide icon by itself. They
    put the host name in the tooltip and accessible label. An absent or unknown
    icon falls back to `laptop` for `local` and `server` for other hosts.
    The Hosts table, host pickers, host selects and errors show both the icon
    and name through the shared components. Tooltips, accessible labels and
    toasts keep names as text. `hostColor` uses the colour override, grey for
    `local`, or one of the eight colours by a stable hash of the name.
    A `host_updated` event updates the icon and colour wherever the host shows.
    The add and edit forms offer the full Lucide catalog with a search field.
    Use default icon clears the override. Opening the picker or drawing the
    first custom icon loads the shared index of names and loaders. Each icon
    loads on demand. The desktop console's status row also uses the host
    icon, with the name in the fact's accessible label. The primary install button
    uses its foreground colour for the host icon.
    (`ui/src/components/host-color.test.tsx::draws the configured icon and falls back to laptop or server`,
    `::repaints every place a host name is drawn when host_updated changes its colour`,
    `::draws the host name of each error, warning and message in its colour, and repaints it live`,
    `ui/src/components/host-icon.browser.test.tsx::fits an icon-only host label and aligns the icon beside a visible host name`,
    `::shows a searchable icon picker within the viewport and focuses its search`,
    `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::keeps the host icon inside the session details row`,
    `ui/src/components/settings-dialog.browser.test.tsx::uses the install button foreground for the target icon on its dark primary background`,
    `ui/src/features/hosts/host-edit.test.tsx::adds a host with name, address, colour and an Advanced remote socket, and shows its row through host_updated`,
    `::edits the colour and clears the icon of local`).

81. The settings dialog shows its settings in named sections, one at a time.
    - A list at the left names the sections in this order: Connection,
      Display, Updates, Terminal, Webhook tunnel, Diagnostics. The list omits a section
      with no content in the current runtime: a browser tab has no Updates and
      no Terminal. There is no Hosts section
      (`ui/src/components/settings-dialog.test.tsx::lists the six sections in order in the desktop app, and opens on Connection`,
      `::lists no Updates and no Terminal section in a browser tab`,
      `::has no Hosts section`).
    - The dialog shows the pane of the current section alone, and opens on
      Connection each time. A hidden pane stays mounted, so a draft or a check
      under way survives a change of section. Each pane has one title, one short
      description, and a line that says if its settings apply immediately or
      on save
      (`::shows the settings of one section at a time`,
      `::opens on Connection again after another section was shown`,
      `::keeps a typed daemon URL while another section shows`,
      `::says in each section when its settings apply`).
    - The list is a vertical tab list. Up and Down move to a section and show
      it, and `aria-selected` marks the current one
      (`::moves through the sections with the arrow keys and marks the current one`).
    - The dialog keeps one size when the section changes, and a long pane
      scrolls. No pane is wider than its space, in a desktop window of 900
      pixels or a browser tab of 400. Where the dialog is narrower than 26rem,
      the list shows icons alone, as rule 110 states for a narrow pane
      (`ui/src/components/settings-dialog.browser.test.tsx::keeps one size and overflows in no section at $width px`).
    - Connection shows the configured daemon address and the event stream
      connection state together, `Retry connection`, the daemon URL field,
      `Save address` and the daemon setup help. Saving the address starts a
      connection attempt and does not confirm success. Retry requests a stream
      reconnection. The help gives daemon startup and TCP listener guidance,
      and expands with the keyboard. The live status announces changes without
      moving focus
      (`ui/src/components/settings-dialog.test.tsx::shows the saved address and live connection state with recovery guidance`,
      `::saves the daemon URL from the button beside the field, and closes`,
      `::shows the field error and saves nothing for an invalid URL`,
      `::announces stream changes without moving focus and gives neutral failure guidance`).
    - `Reset to default` is next to the daemon URL field and resets only its
      draft. The footer holds only `Close`
      (`::resets only the daemon URL draft from the button beside the field`,
      `::keeps the footer to Close alone`).
    - Display holds the theme (Light, Dark or System, which is the default) and
      the host picker (rule 55). A pick applies at once and persists. With
      `local` alone, the section shows the theme only
      (`::picks the theme in Display, and keeps it`,
      `::shows the host picker in Display only with a named host`,
      `ui/src/components/app-shell.test.tsx::picks the host in Settings, and closes Settings when Manage hosts opens the Hosts screen`).
    - Updates holds the release checks (rule 81a), Terminal the terminal choice
      (rule 7a), Webhook tunnel the tunnel switch and state (027, rule 20), and
      Diagnostics the app diagnostics switch
      (`::sends app diagnostics by default and lets the user disable them`).
    - The sidebar connection status keeps daemon logs reachable. Host errors
      remain in Hosts.
81a. In the packaged app, the Updates section of Settings offers release checks
    for this machine, the connected daemon, and named hosts. It identifies the target and
    version before install and shows progress, failures, and relaunch guidance.
    The app checks this machine at startup and every 24 hours while open.
    It notifies the user when a release is available and requires a click to
    install. When the picked host is no longer listed, the target is this
    machine again, and the list shows it. Release selection and installation follow spec 016, rules 22–24.
    (`ui/src/components/release-updates.test.tsx::notifies at startup and installs a tagged release only after a click`,
    `::checks a named SSH host through the connected daemon, from a list with its load and that it is held`,
    `::shows this machine as the target once the picked host is no longer listed`,
    `::checks again after 24 hours without requesting an installation`)


83. Each goal task card shows its host in that host's colour when `host` is
    not `local`. If `host_unreachable` is true, its label says the host
    cannot be reached, and the card's accessible description says the same. A
    long host name is truncated in the label, so the task title keeps its
    room, and the description holds the full name. The label follows
    `task_updated` through the goal task list without a reload.
84. The goals board shows each task whose `goal_id` is null, from every host
    the board reads, under `Goal` (rule 143) as a group of one row (rule 39). A
    review or babysit with a shown original task is the exception: it stands in
    the group of that task (rule 145). The "Active" toggle and
    the title search narrow these rows as they narrow the goals. A board with
    no goal and no task shows the empty state alone, with its "New goal"
    action. A `task_created` or `task_updated` event adds or moves a row, also
    for a task with no goal, with no reload. A goal task and the goal task
    dialog do not change. A far task with no goal is on the board once: where
    the board reads its source host and its worker host, it shows the
    source's row and not the worker's copy.
85. The board header has one "New" button with a menu of three items: Session,
    Task and Goal. Each one opens the New dialog (rule 146) on its kind, and the
    kind of the last create shows the `N` hint. The command palette has "New
    session", "New task" and "New goal", which do the same. Where a goal is
    open, the palette also offers "New task in this goal", the task form of
    that goal.
86. A task with no goal takes one repository, and the New dialog refuses to
    create the task without one. Its repository field searches, and a pick
    closes the search. Its workflow picker starts on "No workflow", its first
    entry. With a workflow it shows one agent row for each column of that
    workflow. With "No workflow" it shows one agent row with no column, and
    sends one agent with no `step` and no `workflow`. It has no `depends_on`
    field. A session is the same request with no workflow and the default skills.
87. The host list of a session and of a task holds the `ready` hosts. Each agent
    row's model picker offers the models of the picked host (its `GET
    /v1/models`), and a host change clears the picked model and effort of every
    row. The repositories and workflows stay `local`'s, so a host change keeps
    the picked repository and workflow. The daemon refuses a host with no
    checkout of the repository before it creates the task (037 rule 95). The
    dialog posts to `POST /v1/tasks` of the settings daemon, with `host` only
    for a host other than `local`, and shows the daemon's reason where the
    daemon refuses the host.
88. The panel of a task with no goal has no goal breadcrumb and reads no goal.
    It shows the task's own `steps`, or no columns for a task with no workflow.

### The turn console

The session console draws a session from the daemon's trajectory (040) as
turns, in the layout and the blocks of the terminal console (008, rules 41
to 57). It lives in `ui/src/features/sessions/trajectory/`, and shares the
composer, the status rows and the find control with
`ui/src/features/sessions/console/`. The daemon folds
the events, and the console folds none: `store.ts` applies the snapshot and
the ops of each update by id. It has the keys of the terminal console in the
form a browser gives them: the two zones, the transcript cursor, the prompt
history and the `?` overlay (rules 120 to 124).

89. The session view shows the turn console, and it reads
    `GET /v1/sessions/{id}/trajectory/stream` (rule 21)
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows the turn console in the session view, with no parameter`).
    From top to bottom, at every width, the console has these regions: the
    header, the transcript, the strip of subagent links (rule 99i), the plan
    line (rule 99a), the input and two status rows (rule 99b). No region
    covers another, and the last ends inside the console. The browser test
    measures it at widths of 560, 360 and 240 CSS pixels, and in a console
    260 CSS pixels high
    (`ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::draws the header, the transcript, the strip, the plan line, the input and two status rows in this order, and only the transcript scrolls, at every width`).
89a. Only the transcript scrolls: it is the one scroll box of the console,
    also with the plan checklist open. The console has no dock, no
    permission card, no answer bar above the input, and no `Open` aside or
    drawer. The open plan checklist takes no more than half of the height
    that the transcript, the strip and the plan line share. A longer
    checklist shows a window of its entries and one row that counts the
    entries above and below it. Each entry of the open checklist takes one
    row, cut with its whole text on hover, at every width. Where only one row
    fits, the counts share the row of the entry, and where no row fits under
    the plan line, the toggle of the line, one entry and its counts share one
    row. A click on a count moves the window by its size, and the wheel over
    the checklist moves it by three entries at most, so each entry can show
    and each control stays whole inside the half
    (`ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::draws the header, the transcript, the strip, the plan line, the input and two status rows in this order, and only the transcript scrolls, at every width`,
    `::keeps every entry of a long checklist in reach within half of the free height, with no scroll box of its own`,
    `::keeps each entry of a checklist to one row at a narrow width, and every entry in reach`,
    `::keeps the counts of a checklist in reach in a very short pane, and every entry with them`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::shows one plan line above the input while a plan has an open entry, and a finished plan in its turn`).
89b. The transcript region holds tabs: the main transcript, and each
    subagent that a link of the strip or its summary row opened
    (`trajectory/transcript-box.tsx`, `trajectory/lane-transcript.tsx`). A
    subagent tab shows the task of the subagent, then its turns with the
    blocks of main. The route answers `?subagent=<id>` with the header of the
    main turn, its lane, prompt, answer, attention, notices and activity,
    around the steps, the segments and the shown steps of the lane (040). The
    tab draws the lane: each turn takes the lane of the subagent, and keeps
    nothing of the main header but its time and its state, so its runs read
    their steps with `subagent=<id>`. A turn of the tab with no segments reads its steps,
    with `subagent=<id>`, when the reader opens its `N steps` row, and its
    earlier steps on `Show N earlier`. Each tab is one scroll box with its
    own scroll (rule 96a) under a transcript key of its own, so each tab
    keeps its own place and follows its end. The agent's output in the lane
    of a tab that does not follow marks `New output` there (rule 96h). A tab
    that does not show stays drawn and hidden, and its scroll puts back its
    place when it shows again, also in a pane mounted again, once the tab
    has drawn its turns (rule 99h). The input always sends to the session
    (`ui/src/features/sessions/trajectory/console-tabs.browser.test.tsx::keeps one place for each tab`,
    `::follows the end of a tab at its end, and sends the input to the session from a tab`,
    `::marks New output in a held subagent tab when the agent writes in its lane, and follows again on a click`,
    `::puts the place of a tab back in a pane mounted again`,
    `ui/src/features/sessions/trajectory/step-detail.test.tsx::reads the steps of a subagent's turn with no segments when the reader opens it, and its earlier steps`,
    `::draws a subagent step as one summary row that opens its tab, and cancels it`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::links main, each running subagent and each subagent of the newest turn under the transcript, and opens one as a tab`,
    `::opens a subagent row in the transcript and keeps its content during a live read`,
    `::keeps a separate scroll place for main and each subagent lane`).
89c. One request is live (`trajectory/live-request.ts`), as 008, rule 38
    states: the oldest pending permission, else the oldest open question. A
    click on an open question, or on the call or an option of a pending
    permission, makes that request live while it is open. When it closes,
    the default picks the next one. Only the live permission marks its pick
    with `❯`. Every open question holds its form, and the live question is
    only the question that takes the answer keys: the focus in the form of
    another question makes that question live. The first click on a choice
    of any open question picks the choice and makes that question live. A
    click on an option in view moves no row of the transcript: the card
    under the click does not change. Each form keeps its step and its
    answers by its question while another question is live
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::makes an open question live on a click, and then the input's keys do not answer the permission`,
    `::picks the option and sends nothing on a click or on Enter while two permissions wait`,
    `ui/src/features/sessions/console/form-card.test.tsx::keeps the step and the answers of each form when another question is live, and back`,
    `ui/src/features/sessions/trajectory/request-clicks.browser.test.tsx::draws the form card of every open question, and only the live one is live`,
    `::makes the question whose form takes the keys live, and its key answers it alone`,
    `::picks a choice of an open question that is not live on the first click, and makes it live`,
    `::moves no transcript row on a click on a choice in view of an open question that is not live`).
89d. A request draws in the lane of its call, and this rule is the one
    place that says so. The daemon puts a permission in the main lane, with
    the subagent that asked it (040): its lane is the subagent's where it has
    one, else main. So a permission that a subagent asked draws under its
    call in the subagent's tab, or as its own block at the end of its turn
    there (rule 93), and main does not draw it. While the live request is out of view of the tab that shows, a
    waiting row shows `◇ permission waiting` or `◇ question waiting` in row 1
    of the status rows (rule 99b), not over the transcript. It covers no row
    of the transcript, and its show and its hide move no row of the
    transcript. It checks again on each drawing, each
    scroll and each change of the rows. A click on the row opens the tab of
    the request, brings it into view, and answers nothing. A question whose
    message would leave its options out of view shows from its first option. A tab that is
    still to read its lane shows the request once the lane is drawn: the
    place the tab kept goes back first, and the request then shows over it. A permission is in
    view where the row of its call is whole in the transcript box. A call
    taller than the box can never be whole in it: it is in view where a part
    of it is. A question is in view where at least half of its options
    show, or half of the box where its options are taller than the box. Its
    options are the rows of its form and its own-answer field, or its
    numbered choices. A form whose head alone shows is not in view
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows a waiting row while the live permission is out of view`,
    `ui/src/features/sessions/trajectory/request-clicks.browser.test.tsx::shows the waiting row in the status row under the transcript, over no transcript row, and moves no row as it shows and goes on a click`,
    `ui/src/features/sessions/trajectory/transcript-requests.browser.test.tsx::puts no waiting button over the last option of a permission at the end`,
    `::shows the waiting button while most options of a question are out of view, also with the head of its form in view`,
    `::shows the options of a question with a long message on a click on the waiting button`,
    `ui/src/features/sessions/trajectory/console-answers.browser.test.tsx::shows a waiting row while the live permission is out of view, and a click on it shows the permission`,
    `ui/src/features/sessions/trajectory/step-detail.test.tsx::draws the picker of a subagent's permission under its call in the subagent's tab, and the waiting row opens the tab`,
    `ui/src/features/sessions/trajectory/console-answers.browser.test.tsx::opens the tab of a subagent's permission from the waiting row, and shows its call once the tab has loaded`).
    Both tests answer the lane in the route's envelope.
89e. The guards of 008, rule 48 hold for an answer by a click, a key or the
    input. Up, Down and 1 to 9 pick an option of the live permission from an
    empty input, and Enter sends the picked option to
    `POST /v1/sessions/{id}/console/input` as `{"text": "<option id>"}`.
    - A click on an option makes its permission live and picks the option.
      With one permission pending and its call in view, the click answers
      with the option (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::answers a pending permission with a click on its option`).
    - With two or more pending permissions, a click only picks, and Enter
      sends nothing (`::picks the option and sends nothing on a click or on Enter while two permissions wait`).
    - With the call of the permission out of view, a click on an option
      brings the call into view and answers nothing; the next click answers
      (`::shows the call of a permission out of view on a click on its option, and answers nothing`,
      `ui/src/features/sessions/trajectory/console-answers.browser.test.tsx::shows the call of a permission out of view on a click on its option, and answers only the next click`).
    - A call taller than the transcript box can never be whole in it: one
      click on an option in view answers
      (`ui/src/features/sessions/trajectory/console-answers.browser.test.tsx::answers with one click on an option in view where the call is taller than the transcript box`).
    - The keys answer only where the box shows the call and the picked option
      together. While either is out of view, the first answer key only brings
      the call into view, with the picked option under it, and changes and
      sends nothing. Where the call and the picked option are together taller
      than the box, Enter sends nothing, and the picker says that the call
      does not fit with the pick and that a click on an option answers
      (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::takes the first answer key of a permission out of view to show it, and changes nothing`,
      `::takes the first key to show a call whose picked option is out of view, and answers nothing`,
      `::sends nothing on Enter where the box cannot show the call with its picked option, and says so`).
    - One answer goes out for a permission until it closes or its post
      fails: the daemon has one receiver, so a second post would answer
      something else. A switch of the live request does not end the wait,
      and nor does a new pane: the console keeps the answer on its way with
      the session (`console/console-view-state.ts`), so a pane that Expand,
      Collapse or a change of tab mounts sends no second answer
      (`::sends one answer for a permission until it closes, also across a switch to a question, and answers again after a failed post`,
      `::sends no second answer for a permission from a pane that Expand or Collapse mounts while its answer is on its way`).
    - While a permission is pending, the input sends no text and Retry sends
      no refused text: the daemon takes any input then as the answer of the
      permission, and text that names no option cancels it. The console says
      so, and the text stays (`::sends no text, and retries no refused send, while a permission waits: the daemon would take it as the answer`).
    - A drag answers nothing: a press that moves more than 4 CSS pixels from
      where it started, at any time before its release, or a release that
      leaves text selected (`trajectory/drag-guard.ts`,
      `::answers nothing on a drag that starts on an option`,
      `::answers nothing on a drag that leaves an option and comes back to it before the release`).
      The same drag on a head row, such as a run handle, opens and closes
      nothing. A click from the keyboard is a click. Native text selection
      stays the browser's
      (`::opens and closes nothing on a drag that starts on a head row, and opens it on a click`).
    - A new permission starts on its first `allow_once` option, else on its
      first option that is not `allow_always`. Where every option allows
      always, none is picked, and Enter sends nothing until a key picks one
      (`::starts a permission whose every option allows always on no option, and Enter sends nothing`).
    A click on a choice of the live question's form does what its key does,
    and a drag that starts on a choice answers nothing. The terminal's guard
    for a picker whose bar cannot show the whole call has no browser form:
    the picker wraps the call whole, so the guard is not there.
89f. Each block that the cursor of 008, rule 45 selects has one stable key in
    the DOM, its `data-item`: `brief:<turn>`, `prompt:<turn>`,
    `message:<step>`, `question:<step>`, `permission:<step>`, `run:<run>`,
    `step:<step>`, `group:<first step>`, `notice:<step>` and `plan:<plan>`. A
    stream update keeps each key
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::gives each item of the transcript one stable key in the DOM, which a stream update keeps`).
90. A turn shows as 008, rules 41, 42 and 59 state. Each turn starts with a
    divider: the start of the turn as the local time of day, `HH:MM`, its
    duration once it ended, and `✗ failed`, `⊘ cancelled` or `⊘ interrupted`
    where it did not end well, in the forms 008, rule 41 gives. The seat
    brief is one folded row, `System instructions · N lines`, that opens to
    its whole text. Then come the
    prompt, and the messages and the questions of `TurnDto.segments` in
    order, each whole, with each run between them as one collapsible
    (`ui/src/features/sessions/trajectory/layout.test.tsx::separates the blocks of a turn by one gap, at one left edge, under a divider on each turn`,
    `::says on the divider how a turn ended where it did not end well`,
    `::says on the divider why a completed turn stopped for a reason other than end_turn`,
    `ui/src/features/sessions/trajectory/segments.test.tsx::shows whole messages and answered questions between tool runs`,
    `::shows the seat brief as one folded row above the whole prompt, and keeps the untrusted highlights`,
    `::pages one open run by its cursor and keeps messages between run handles`).
    A turn with no segments still shows: its steps split at each message and
    question, as the terminal console splits a lane (`trajectory/run-summary.ts`).
    Its answer shows as the agent's message where no message step holds it.
    Where the console holds fewer steps than the turn has, one row, `N
    steps`, reads them, and the runs they split into open with it
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::draws a turn with no segments as its divider, its prompt, one row that reads its steps, and its answer`,
    `::reads the steps of a turn with no segments, and shows them in its runs in their order`,
    `ui/src/features/sessions/trajectory/run-summary.test.ts::splits the steps of a turn with no segments at each message and question`).
90a. Each message shows whole as rendered Markdown, and its left edge says
    who speaks: a typed prompt has a bar in the accent colour and no label, a
    daemon prompt has a bar in the information colour under a head row
    `Developer`, and an agent message has no head row. All bodies start at
    one column. Prose wraps at 100 characters at most. A prompt longer than
    12 lines shows its first 8 lines and a row `… N more lines`, which shows
    it whole. The browser counts source lines, as its rows change with the
    width. Untrusted prose keeps rule 114's highlight in every message
    (`ui/src/features/sessions/trajectory/layout.test.tsx::marks each actor by its edge, and gives only a Developer and a Question a head row`,
    `::wraps the prose of a message at 100 characters at most`,
    `::shows a long prompt's first 8 lines and a row that shows it whole`,
    `ui/src/features/sessions/console/blocks.test.tsx::renders a developer prompt as full Markdown under its head row`).
91. A run handle is a button with a chevron and `aria-expanded`. It says what
    the run did, from the kinds of its calls, where the console holds every
    step of the run: `Explored 3 files · 1 search` for reads and searches
    alone, else the verbs in order, as `Read 2 files · edited 1 file · ran 2
    commands`. Else it counts the calls, `4 tools`. A run with no call is
    `Thinking`, unless the console holds its steps and none is a thought: then
    it counts its steps. The failed, cancelled and running counts follow, and
    the added and removed lines of its edits and its elapsed time are one
    column at the right edge. The chevron and the label draw in `text-muted-foreground`, as the `… N more lines` button does; the failed, cancelled and running counts, the line counts and the time keep their own colors
    (`ui/src/features/sessions/trajectory/layout.test.tsx::gives a step row, a group row, a run handle and a plan row one height, width, hover and focus ring`,
    `ui/src/features/sessions/trajectory/run-summary.test.ts::says Explored for reads and searches alone, and counts the distinct paths a read read`,
    `::says the verbs in order where the run did more than read`,
    `::counts the calls of a run whose steps the console does not hold`,
    `::says Thinking for a run with no call, and counts the steps of one with no thought`,
    `ui/src/features/sessions/trajectory/layout.test.tsx::labels a run with no call Thinking, and a run whose steps are not read by its count of calls`,
    `::puts the lines an edit changed and the time of a run in one column at the right edge`).
    Opening a run reads its steps through the steps route with the run's `before` cursor.
    Paging stops at the page that holds the first step of that run. Read and search groups stay inside the run.
    A run holds the steps from its first step up to the step its cursor names, or to the last step of the turn.
    The steps show in the order of the steps route and of the trajectory. The console compares no step ids as text:
    a message step id, `<id>:output:<n>`, does not sort by time against the other step ids.
    An open run shows all its steps in their order when an assistant message follows it, when a question follows it, and when it is the last run of the turn.
    A closed run reads no step, whatever its calls did: the run reads its steps once it opens.
    Each step disclosure and group disclosure has a chevron.
    (`ui/src/features/sessions/trajectory/segments.test.tsx::pages one open run by its cursor and keeps messages between run handles`,
    `::opens a run to its steps in the daemon's order when an assistant message follows it`,
    `::opens a run to its steps in the daemon's order when a question follows it`,
    `::opens a run to its steps in the daemon's order when it is the last run of the turn`).
92. A closed run shows only its handle. Its running steps, its failed calls and
    its calls that wait on a permission are in its fold, with its other steps,
    and an open run shows every step in the fold, in order. The transcript
    changes height only where the reader opens or closes a fold: a call that
    starts, ends or fails adds no row outside its fold and removes none. The
    handle counts the failed, cancelled and running calls, and row 1 of the
    status rows says them while the turn runs (rule 99b). A step whose detail
    the reader opened stays where it is, open, when it ends (rule 96j).
    The latest streamed step wins over a previously read step.
    Errors, warning notes and compactions remain visible when the run closes.
    A call that waits on a permission is in the fold with its picker. The
    waiting row of rule 89d, or the first answer key, opens the run that holds
    the call (rule 93).
    (`ui/src/features/sessions/trajectory/segments.test.tsx::keeps a running step in the fold of a closed run, and adds no row outside it when it ends`,
    `::keeps a running step in the fold when its run starts outside the snapshot`,
    `::keeps a failed call in the fold, and reads no step of a closed run that holds one`,
    `ui/src/features/sessions/trajectory/segments.test.tsx::keeps errors, warnings and compactions visible when a run closes`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::keeps the running call of a running turn in the fold of its closed run, and streams its text`).
92a. A missing message or question loads when its turn enters view.
    A leading run with messages or questions reads from its cursor through all older pages.
    Once read, its messages and questions show whole between the tool runs, in the daemon's order.
    Opening these tool runs uses the pages already read.
    (`ui/src/features/sessions/trajectory/history.test.tsx::loads leading main history once per page with whole ordered content and Find`,
    `ui/src/features/sessions/trajectory/history.test.tsx::loads leading subagent history once per page with whole ordered content`).
    A loading line shows during that read. Each question is the message of rule 94a.
    Find includes shown messages, questions, options, answers and seat briefs.
    A subagent tab reads its lane and uses the same turn renderer.
    (`ui/src/features/sessions/trajectory/segments.test.tsx::reads missing older messages when the turn enters view and shows a loading line`,
    `::shows whole messages and answered questions between tool runs`,
    `::finds shown messages, seat briefs, question options and answers`).
93. A pending permission in the `attention` of a turn draws its picker under
    the row of its call in the transcript, once, in turn order, while its run
    is open. While its run is closed, the call and the picker are in the fold,
    and showing the request (the waiting row, a click on it, or the first
    answer key) opens the run, in main and in a subagent tab
    (`trajectory/permission-block.tsx`). The call is the one linked to the
    permission, else the one of its tool call id in its own turn and lane
    (`ui/src/features/sessions/trajectory/console-answers.browser.test.tsx::opens the tab of a subagent's permission from the waiting row, and shows its call once the tab has loaded`). The picker has a
    top rule `◇ permission` in the warning colour, then the question, then
    the exact call it allows, bold and whole, the reason of the AI where it
    gave one, and the numbered options. An option whose answer lasts after
    this call, `allow_always` or `reject_always`, has a `remembered` tag in the
    warning colour. A permission whose call no run of its turn draws, in the
    lane of its call (rule 89d), draws as its own block at the end of its
    turn, with `asked by subagent <name>` where a subagent asked it. Nothing
    above the input repeats the permission or its options
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::keeps a pending permission in the fold of its closed run, opens the run from the waiting row, and answers it with its keys from an empty input`,
    `::draws a pending permission once, under its call in an open run, and not in a closed one`,
    `ui/src/features/sessions/trajectory/step-detail.test.tsx::draws the picker of a subagent's permission under its call in the subagent's tab, and the waiting row opens the tab`).
94. An open question and each error in the `attention` of a turn always
    show, whatever the fold. An open question draws one time in the
    transcript, as the message of rule 94a. Each open question holds its
    form in its message (`console/form-card.tsx`), read from
    `GET /v1/sessions/{id}/questions`, and the form posts its answer to the
    question's own route. The live question (rule 89c) is the one that
    takes the answer keys. A failed read of the questions shows
    its error with a Retry that reads them again. Where `attention_more` is
    above zero, one row gives the count. It is a
    disclosure with `aria-expanded`, and it reads the steps of the turn
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::always shows an open question and each error, holds the question's form in its message, and counts the rest in one row`,
    `::says a failed read of the questions, and reads them again on Retry`,
    `::keeps the attention count as a disclosure once the fold is open`,
    `ui/src/features/sessions/console/form-card.test.tsx::draws an open question once in the transcript, and holds its form in its message`).
94a. Each question of a turn draws in the transcript in turn order
    (`trajectory/question-message.tsx`). An open question is a message with
    the head `◇ Question` in the warning colour and the body indent of the
    other messages. It shows the question text as Markdown, then each choice,
    numbered with the keycap of rule 22f, with its description. For a form elicitation (rule 22f), the
    message also shows each question of the form: its short title where the
    form has several, its field description as Markdown, and its choices.
    The console keeps each form that a read of
    `GET /v1/sessions/{id}/questions` listed, so the message keeps it after
    the question closes. A question with no form read shows the options of
    its step: the message, the first choice field and the answer (Known
    gap). The recommended choice has a `recommended` tag, with its
    reason where the agent gave one. A choice title with the
    case-insensitive suffix "(Recommended)" has the tag and no suffix. A
    question that is over is one folded row of what came of it: `✓ Answered
    · <answer>`, `⊘ Declined` or `⊘ Cancelled`. Opened, it shows the whole
    question and its choices, then the answer as a User message, or one
    status line, `declined` or `cancelled`. A turn without segments draws
    each question of its steps and its `attention` the same way, in the
    order asked, before its answer, and never as a step row
    (`ui/src/features/sessions/trajectory/question-message.test.tsx::draws an open question in turn order as a message with the head ◇ Question, its numbered choices and the recommended tag`,
    `::folds an answered question to one row of its answer, which opens to the question and the answer as a User message`,
    `::folds a declined or a cancelled question to one row, which opens to one status line`,
    `::draws the questions of a turn without segments in their order, before the answer`,
    `::marks a choice whose label ends with (Recommended) where the step names no recommendation`,
    `ui/src/features/sessions/console/form-card.test.tsx::answers a form in its message, and folds it to one row that opens to every question of the form`).
95. The composer is the one of rules 22, 22b, 22e and 23c. A sent
    prompt shows `queued` until a newer console turn holds its text: the
    prompt's `text` as it was submitted (040), which leaves out the seat
    brief, else its content where a daemon sends no `text`. A prompt that
    only ends with the same text holds another text. Each turn takes one
    queued prompt, once. A message of the daemon's queue shows in the list
    of rule 22i in any console, and takes the place of the sent prompt of the
    same text (021 rule 30). A refused prompt stays with Retry and Edit, and where the
    echo of an identical send took its entry, the refusal clears the entry
    that echo left behind (rule 95). Stop and Escape post the cancel, and
    ⌘Escape moves the keyboard to the pane's Close button and closes
    nothing (rule 23). The slash commands come from the `commands` of the
    session's state. The draft and the refused prompts are retained in memory
    per daemon address and session, as rule 99g says: another session starts
    with its own, and a refusal that lands after the pane moved goes to the
    session that sent it
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::sends a prompt as queued, and drops the queued block once a turn holds it`,
    `::keeps a refused prompt with Retry and Edit`,
    `::shows the daemon's queued message to a console that did not send it`,
    `::shows a sent prompt once when the daemon queues it`,
    `::keeps the draft and the refused prompts apart for each session`,
    `::cancels a running turn with Stop and with Escape`,
    `::moves the keyboard to the pane's Close button on ⌘Escape, and closes nothing`,
    `::lists the agent's slash commands from the session state`,
    `ui/src/features/sessions/trajectory/store.test.ts::keeps a queued prompt until a newer turn holds its text`,
    `::takes one queued prompt per echo, whatever revision follows`,
    `::takes a queued prompt away when its echo carries the seat brief ahead of it`,
    `::keeps a queued prompt when another prompt only ends with its text`,
    `::clears the entry an identical send's echo left behind when a send is refused`).
96. Older turns. A page of whole turns before the oldest one loads, with
    `GET /v1/sessions/{id}/trajectory?before=<turn id>`, while `has_older`
    is true. A page loads when the reader's scroll comes within one view
    height of the top, and while the loaded turns do not fill the view. The
    block at the top edge keeps its place when a page arrives (rule 96e).
    The page starts at the oldest turn of the history read whole. A turn the
    stream brings from before it, such as an old turn whose error a
    diagnosis names, is held but not shown until the pages reach it. Such a
    header can carry no prompt and no answer. The turn then keeps the
    stream's state and attention and the page's prompt and answer, whichever
    of the two comes first. A later header with no prompt or answer keeps
    the ones the reader loaded
    (`ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::loads a page of older turns once the reader's scroll comes within one view height of the top, and holds the top block as it arrives`,
    `::loads pages of older turns while the loaded turns do not fill the view`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::loads older turns at the top`,
    `::reads older turns from the history it holds, not from an old turn the stream brought`,
    `ui/src/features/sessions/trajectory/store.test.ts::keeps a turn the stream brings from before the history out of view and off the cursor`,
    `::keeps the page's prompt and answer, and the stream's newer attention, when the stream came first`,
    `::keeps the prompt and answer the reader loaded when a partial header comes after the page`).
97. A `resync` or a drop reconnects on the event stream's backoff. The new
    snapshot replaces the state and drops the older turns and the step pages
    loaded before it, so no item shows two times. An update whose `rev` the
    console holds already changes nothing
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::replaces the state on a reconnect and shows no item two times`,
    `ui/src/features/sessions/trajectory/store.test.ts::replaces a turn and a step by id, so an upsert never shows an item two times`,
    `::ignores a revision it has applied already`,
    `::replaces the state with a snapshot and drops the pages loaded before it`).
96a. Follow. One module moves each transcript box
    (`trajectory/transcript-scroll.ts`). It is the only code that writes the
    scroll offset of the box, and the only owner of the follow state. Each
    change of the follow state has one named cause of rules 96b, 96d, 96f
    and 96g. The UI uses no scroll library and no virtual list library.
    While the view is at the end, each new output keeps the last line in
    view. The move is instant, with no animation: the module moves the box
    when the rows change, before the frame paints. This also holds in the
    docked session panel while the agent writes on each frame
    (`ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::keeps the last line in view at once on each new output, with no animation`,
    `::follows the end in the docked panel while the agent writes on each frame`).
96b. Leave follow. A scroll up by the reader, of any size, stops the follow
    at once: a wheel or trackpad turn, the scroll bar, a key (`ArrowUp`,
    `PageUp`, `Home`, `Shift` and space) and touch. A wheel turn or a key up
    stops it before the box moves. An open of a block, a close of a block and
    a cursor move on a row stop the follow too. So does each reveal: Find,
    a prompt jump and the out-of-view permission row. A view that follows is
    at the end, and there a close always leaves the transcript too short to
    hold its head: the view rests at the end and follows (rule 96g). There
    is no distance threshold: a move of the reader under 1 CSS pixel stops
    the follow too. After the follow stops, the view never returns to the
    end by itself
    (`ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::stops the follow at once on a wheel turn up of one pixel, and the view never returns to the end by itself`,
    `::stops the follow on PageUp, ArrowUp and Home`,
    `::stops the follow when the reader moves the scroll bar up by one pixel`,
    `::stops the follow when the reader moves the scroll bar up by less than one pixel`,
    `::stops the follow on a touch that scrolls the view up`,
    `::stops the follow when the reader opens a block or moves the cursor`,
    `ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::rests at the end and follows where a close leaves the transcript too short to hold the head`).
    The headless browsers draw no scroll bar, so the scroll bar test presses
    and releases the real mouse on the edge of the box and moves the box
    between the two. The touch tests and the test of a move under 1 CSS pixel
    run in Chromium alone: only its driver gives a native touch scroll, and
    WebKit keeps a whole-pixel offset.
96c. Nothing else stops the follow. A move of the box that the reader did
    not make keeps the follow, and the view goes back to the end at once: a
    move as WebKit makes when a form in the transcript takes the focus, and
    a change of the view height. The reader's move is one that comes during
    a press or a touch on the box, or up to 500 ms after the reader's input,
    as a box that scrolls off the main thread tells of a move late. A wheel
    turn or a scroll key grants a move in its own direction only: a turn
    down at the end does not make a move up the reader's. `Tab` into the
    box, and a touch or a press that moved more than 4 CSS pixels or under
    which the box moved, as a swipe or the scroll bar, grant a move in
    either direction after they end. A plain click and a tap on the text
    grant nothing. A native touch scroll cancels the pointer of its touch
    before the box moves, so the touch itself, not its pointer, holds the
    gesture. A key inside a question form is the form's: an arrow key there
    moves the focus between its rows, and does not stop the follow. A focus
    change inside the form does not scroll the transcript
    (`ui/src/features/sessions/trajectory/transcript-requests.browser.test.tsx::keeps the follow on an arrow key inside a question form`,
    `::does not scroll the transcript on a focus change inside a question form`,
    `::keeps the follow on a focus change inside a question form`,
    `ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::keeps the follow when the box moves with no input of the reader`,
    `::keeps the follow when the box moves up by itself just after a click on the text`,
    `::keeps the follow when a row takes the focus by itself just after a wheel turn down at the end`,
    `::keeps the follow when a row takes the focus by itself just after a tap on the text`).
96d. Resume follow. Only these causes start the follow again: a scroll down
    by the reader that comes within 2 CSS pixels of the end, `Jump to
    latest`, the End key (rules 120 and 121), a send of a prompt (rule
    96f), and an answer of the reader to a question or a permission. An
    answer follows also where a click on an option of a permission out of
    view stopped the follow (rule 89e)
    (`ui/src/features/sessions/trajectory/transcript-requests.browser.test.tsx::follows the end again on an answer to a question`,
    `::follows the end again on an answer to a permission, also after a click on its option out of view stopped the follow`).
    The end that counts is the end of the rows as the last change of
    the rows left them: rows that grow in the same frame as the reader's
    scroll do not keep the view held, and a scroll to where the end was
    before new output is not at the end. No timer, no new output and no move
    of the box without the reader's input starts the follow. In a held view,
    such a move keeps the place where the box went, so the view never fights
    a scroll whose input it could not see
    (`ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::starts the follow again on a scroll down to within 2 px of the end, and not 3 px from it`,
    `::starts the follow again on Jump to latest and on End, and not on new output`,
    `::does not start the follow on a scroll down to where the end was before new output`,
    `::does not start the follow when the box moves down to the end by itself in a held view`).
96e. Hold. While the view does not follow, the block at the top edge of the
    view keeps its offset from the top of the box. The block is the deepest
    element with a key (`data-item`, `data-step-detail`, `data-step-group`,
    `data-step-id`, `data-run-id` or `data-turn-id`) that crosses the top
    edge. The offset holds for output below, a block above that grows or
    shrinks, older turns that load, and a change of the view height. The
    macOS webview (WKWebView) has no CSS scroll anchoring, so the module
    holds the block in script, on each change of the rows and each resize,
    and the box sets `overflow-anchor: none`. A question or a permission
    folds or goes when it gets an answer, so where its card crosses the top
    edge, the block under the card holds its offset. A card under the top
    edge that folds or goes moves no block above it
    (`ui/src/features/sessions/trajectory/transcript-requests.browser.test.tsx::holds the view when a question card above folds as it gets an answer`,
    `::holds the view when a permission card at the top edge goes as it gets an answer`,
    `::holds the block at the top when a card under it folds or goes as it gets an answer`,
    `ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::holds the block at the top while output arrives below and a turn above grows and shrinks`,
    `::holds the block at the top while a block above shrinks and one under grows by as much`,
    `::holds the block at the top when the view height changes`,
    `::loads a page of older turns once the reader's scroll comes within one view height of the top, and holds the top block as it arrives`).
96f. Send. A send of a prompt moves the view to the end and starts the
    follow: the main transcript, where the prompt shows, and the subagent
    tab that shows
    (`ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::moves the view to the end and follows on a send of a prompt`,
    `ui/src/features/sessions/trajectory/console-tabs.browser.test.tsx::moves a held subagent tab to its end and follows on a send of a prompt`).
96g. Open and close. The head that the reader clicked keeps its place when
    its block opens and when it closes. The view makes no move to show the
    body, and there is no spacer under the rows. A head is a control with
    `aria-expanded` in the transcript: a run handle, a group row, a step row,
    the row that reads the steps of a turn, a plan line or a count row. A
    click on the control that shows the folded lines of a text
    (`data-fold-control`) opens the section of that text, and the head is
    the section. Where a close makes the transcript too short to hold the
    head, the view rests at the end and follows
    (`ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::keeps the head of a run in place as it opens, and makes no move to show its body`,
    `::keeps the head of a run in place as it closes`,
    `::keeps the section of a folded output in place as its lines show`,
    `::rests at the end and follows where a close leaves the transcript too short to hold the head`).
96h. Jump and mark. `Jump to latest` shows while the view does not follow.
    It carries the mark `New output` when the agent wrote output after the
    follow stopped. The mark comes from the agent's events: a stream update
    that upserts a turn, upserts a step or appends text marks the tab of its
    lane, main or a subagent's, also where it grows no row. Measured pixels
    give no mark. A late read of
    old detail gives no mark, such as a step detail, Raw or a page of older
    turns. A click on `Jump to latest` starts the follow and clears the mark.
    The rows end with room for `Jump to latest`, so at the end it does not
    cover the last option of a card. While its corner lies over an option of
    an open question or a permission, `Jump to latest` does not show, and a
    click there goes to the option
    (`ui/src/features/sessions/trajectory/transcript-requests.browser.test.tsx::puts no Jump to latest button over the last option of a permission at the end`,
    `ui/src/features/sessions/trajectory/request-clicks.browser.test.tsx::gives a click aimed at a choice in the corner of Jump to latest to the choice`,
    `ui/src/features/sessions/trajectory/transcript-restore.browser.test.tsx::shows Jump to latest while the view does not follow, and New output once the agent writes`,
    `::gives no New output mark for a late read of a step detail or a page of older turns`,
    `ui/src/features/sessions/trajectory/console-tabs.browser.test.tsx::marks New output in a held subagent tab when the agent writes in its lane, and follows again on a click`).
96i. Selection. A pointer drag of more than 4 CSS pixels that selects text
    in the transcript stops the follow. A click stops nothing
    (`ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::stops the follow on a pointer drag of more than 4 px that selects text, and not on a click`).
96j. A step detail that the reader opened stays open, and in place, when its
    step ends. Its open state is the console's, not the row's
    (`trajectory/row-folds.ts`), so a row that moves between lists keeps it.
    In an open run, the ended step stays where it was, open (rule 92)
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::keeps a step detail the reader opened open, and in place, when its step ends`,
    `ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::keeps a step detail the reader opened open and in place when its step ends`).
    Rules 96 to 96j, 99f and 99h are proven with real layout in headless
    Chromium and headless WebKit, by `npm run test:browser` (`ui/AGENTS.md`,
    "Browser tests"). Each test moves the view with real wheel, key and
    mouse input where the browser driver gives it. A place is compared to
    1 CSS pixel, as WebKit keeps a whole-pixel scroll offset under rows laid
    out in fractions of a pixel.
98. The turn console uses the app's tokens in both themes. No source of it
    names a fixed colour, and nothing it draws shows one, in the light or the
    dark theme, the shared parts of `console/` included. The marker of the
    shared question form takes the token `--question-fg`, which the console
    sets on the form's wrapper
    (`ui/src/features/sessions/trajectory/tokens.test.ts::names no fixed colour in any source of the turn console`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::draws every part with the app's tokens, shared cards included, in both themes`).
99. The status rows (`trajectory/status-slot.tsx`) and the find control
    (`trajectory/find-slot.tsx`) are named mount points, each in its own
    file. The status rows show the facts of rule 99b
    (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows the session's status and the running turn in the status row, and no token totals`).
#### The live state of the session

Rules 99a to 99i show the live state of the session outside the activity
fold, and keep the reader's view. The data comes from the session state, the
plans and the `note` and `compaction` steps of the trajectory (040).

99a. While a plan has an open entry, one plan line shows above the input,
    under the strip (`trajectory/plan.tsx`, 008, rule 54). It is the newest
    such plan, as `Plan <done>/<all> · <current entry>`. The current entry is
    the first `in_progress` entry, else the first entry not `completed`. The
    line is a disclosure with `aria-expanded`, and a click opens it to the
    checklist of the entries: `☑` done, `◐` in progress, `☐` the rest. The
    open checklist takes no more than half of the free height, and a longer
    one shows a window of its entries (rule 89a). A plan with every entry `completed` leaves the line
    and shows in the turn that last changed it, as the same line, closed. A
    removed plan and a plan with no entries and no text show nowhere
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::shows one plan line above the input while a plan has an open entry, and a finished plan in its turn`).
    A `markdown` plan with text has the same line, `Plan · <first line>`, and
    no count. It is always open, so it stays above the input until a later
    version replaces its text or a `plan_removed` removes it. A click opens
    it to its text, rendered as a message is (`components/markdown.tsx`).
    The text has no scroll box of its own: the open plan takes no more than
    half of the free height, and a longer text is cut there (rule 89a). The
    text is set in the prose font, no wider than 100 characters
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::shows a markdown plan above the input as its text, replaces it by a later version, and drops it when removed`).
    The layout is proven in real browsers: `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::shows a long open markdown plan in half of the free height, with one scroller, the prose font and the paragraphs cut`.
99b. Two status rows show under the input, with the facts of 008, rule 57.
    Row 1 shows, in this order: the state icon, the state word with the count
    of the running tools and the title of the newest, the clock of the running
    turn, the failed calls of the turn (`2 failed`, in the danger colour) and
    the count of the subagents that run now (`2 agents running`). The state
    word is one of `starting`, `idle`, `thinking`, `running <N tools · title
    of the newest>`, `waiting for you`, `failed` and `ended`. While calls of
    the running turn run, it says `running 2 tools · Run the tests`, and
    `running 1 tool · Run the tests` for one: the count of the calls that run
    or wait to run, and the title of the newest. The counts are the larger of the
    calls in the live step window and the calls the runs of the turn count.
    The trajectory supplies the newest title even before the window, without a
    transcript page read. The failed fact counts the
    failed calls of the running turn, and shows only where there is one. The
    terminal console says the same text (008, rule 57). The state word comes from the `session.status` of the
    trajectory, and from the status of the session row only until the first
    snapshot. `thinking` and `running` show only while
    `session.running_turn_id` names a turn, and the send options with Stop show only
    then (rule 22). `waiting for you` shows in the warning colour while a
    permission or a question is open, whether a turn runs or not. The text
    of the tools is cut with an ellipsis and takes no more than half of the
    row. Row 1 shows `? keys` at its right edge, as 008, rules 57 and 60
    state, and a click on it opens the overlay of rule 124. While the live
    request is out of view, row 1 also shows the waiting row of rule 89d
    after the clock, in the warning colour. It never drops, and row 1 keeps
    its height
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::words the state as starting, idle, thinking, running with the tool, failed or ended`,
    `::shows waiting for you in the warning colour while a permission or a question is open`,
    `::shows waiting for you for an open question while no turn runs`,
    `::counts the subagents that run now in row 1`,
    `::says how many tools run and the title of the newest, and how many calls of the turn failed`,
    `::counts the calls of the whole turn in the status row, also those before the window of its steps`,
    `::uses the turn title for a running call before the steps window`,
    `ui/src/features/sessions/console/status.test.tsx::holds the turn activity to half of the row, cut with an ellipsis, and never cuts a fact`,
    `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::takes the state word and the busy state from the trajectory once its snapshot came`,
    `::shows a turn activity and Stop while running_turn_id names a turn, whatever the session row says`).
    Row 2 shows on its left side the seat with its step (`agent · develop`),
    `on <host>`, the model and the mode, with ` · ` between them. Its right
    side touches the right edge, at least 16 CSS pixels from the left side,
    and shows the context meter, the session tokens and the cost: a bar of 8
    cells, the share and the context size, `↑1.2M 89.1% ↓45k`, and `$1.42`.
    The cost is the `usage.cost_usd` of the session (rule 31a), not the total
    that the agent reports, and its accessible name says `Cost: $1.42` or
    `Cost: ~$1.42, estimated`
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::marks an estimated cost of the session as an estimate, and shows no figure for an empty one`).
    The tokens are the figure of the app (`components/token-figure.tsx`,
    `cachedShare`). A fact the state does not have is left out. The model
    shows by the name of its config option where there is one. The share
    and its bar show in the warning colour from 80% and in the danger
    colour from 95%, compared before the share is rounded. Each fact has an
    accessible name that says what it is, such as `Model: Opus 5.5` or
    `Context used: 25%`
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::shows the state and the clock in row 1, and the seat, the host, the model, the mode, the context, the tokens and the cost in row 2`,
    `::follows a session_patch in the model of the row`,
    `::shows the context in the warning colour from 80% and in the danger colour from 95%`).
    A narrow row drops whole facts and never cuts one to a part of its words
    or draws text over other text. Each row measures each fact at its whole
    width and drops facts until the rest fit. Row 2 drops the tokens, the
    mode, the context size, the bar, the seat and step, the host, the cost,
    the model, and the share last. Without its bar, the share says `ctx 42%`.
    Row 2 hides only where it holds no fact, whatever the height of the
    transcript: the console measures no height for it. The terminal's row 1
    shows the model, the context and the cost where row 2 does not show;
    each of them is a fact of row 2, so the web row 1 never shows them. Row 1
    cuts the tool first and keeps at least 64 px of it, then drops the count
    of the subagents whole
    (`::drops whole facts of a narrow row 2 in rank order, and the context share last`,
    `::says the context share as ctx once its bar has dropped`,
    `::shows row 2 whatever the height of the transcript, keeps its facts out of row 1, and drops the count of the subagents of a narrow row 1 whole`,
    `ui/src/features/sessions/console/status.test.tsx::holds the turn activity to half of the row, cut with an ellipsis, and never cuts a fact`).
    jsdom lays out nothing, so those tests give the widths. The browser test
    of rule 89 shows both rows whole at widths from 560 to 240 CSS pixels.
99c. A warning note and a compaction always show as lines of their turn,
    whatever the fold, and an error shows as rule 94 says. The console takes
    the warning notes and the compactions from the `notices` field of the
    turn (040). It reads no page of steps to find them. A compaction line
    says it runs, ended, or failed with its error. An info note is a row of
    the open activity fold alone: it is not a line of the turn, nor one of
    the last rows of a running turn (`trajectory/notices.tsx`). A finished
    compaction with a summary opens it from its line (rule 135)
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::shows the warnings and the compaction of a closed turn from its notices, and reads no steps for them`,
    `ui/src/features/sessions/trajectory/segments.test.tsx::keeps errors, warnings and compactions visible when a run closes`).
99c1. Where `notices_more` is above zero, one row gives the count, open fold
    or closed, as `N more notices`. It is a disclosure with `aria-expanded`,
    and it opens the steps of the turn. In an open fold, a warning or a compaction among the
    steps read shows as a line of the turn too, once, in time order, ties by step ID
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::counts the notices of a turn that its notices do not hold in one row, which opens the steps of the turn`).
99d. An answered permission is a mark on the row of its call, found by the
    call's `permission` id or by its tool call id, and not a row of its own
    where the call's row shows. The mark gives `✓` or `✗` by the kind of the
    option chosen, the option's label, and who decided: `you`, `AI`, a
    learned rule or `auto`. An allow that `auto` or a learned permission gave
    has no mark. An allow by the AI or by a person is a mark in the muted
    colour, and a rejection is one in the danger colour. The open detail of
    the call shows the answer and who decided, for each decider
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::marks an answered permission on the row of its call, with who decided`,
    `::marks only what a person or the AI allowed, or anything rejected, and says who in the detail`).
    The daemon keeps a permission in the main lane, and the route of a
    subagent's lane sends no permission (040). So the console keeps each
    permission the session showed with the session
    (`console/console-view-state.ts`), and the call of a subagent's lane
    finds its answer there, also after a later snapshot holds no step of the
    permission. The newest version is the stream's over a page read, and an
    answered or closed permission is never replaced by a pending one, as a
    page that answers late can hold the permission from before its answer.
    A call finds an answer by its exact `permission` id from any source:
    the kept answers, the steps its run read and the live steps. It finds
    one by its tool call id only where the permission is of its own turn
    and its own lane, the subagent's for a permission a subagent asked: a
    tool call id can come again in a later turn, and main and a subagent can
    share one in the same turn
    (`ui/src/features/sessions/trajectory/step-detail.test.tsx::marks the answer of a subagent's permission on its call in the tab, after the update and after a later snapshot`,
    `::keeps the answer of a subagent's permission when a page read before the answer lands after it`,
    `::matches an answer to a call of a later turn only by its permission id, where the tool call id comes again`,
    `::keeps a subagent's answer off a call of main that shares its tool call id in the same turn`).
99e. The title that the agent gives the session shows as the subtitle of the
    console, under its stream line, and a `session_patch` changes it. A session
    with no title has no subtitle: the console never repeats the heading of the
    session panel
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::shows the title that the agent gives as the subtitle of the console`,
    `::shows no subtitle when the agent gives no title, so the console never repeats the panel title`).
99f. Find (`trajectory/find-slot.tsx`, over `console/transcript-find.tsx`) searches the loaded turns and the
    loaded steps: the prompt as shown (a daemon prompt without its seat brief) and the answer of each turn shown, and each
    step the console holds for it, including live steps, full pages, attention
    and the notices of the turn. Each step appears once by ID.
    Find opens the matching block, marks its row and shows it near the top of the view (rule 96e).
    The reveal stops the follow (rule 96b).
    A row that is drawn only after its fold opens and reads its steps shows once it is drawn.
    Next and Previous select occurrences. The app input provides a visible focus ring.
    Cut step titles, plan entries and subagent links show their whole visible text on hover.
    Their accessible text remains whole. A step row retains its clock tooltip.
    Tests: `console/transcript-find.test.tsx::reveals the transcript block for Next and Previous`,
    `::uses the app input and its visible focus ring`,
    `trajectory/console-state.test.tsx::opens the closed block and scrolls to the marked Find match`,
    `trajectory/transcript-hold.browser.test.tsx::shows a Find match in view once its run reads the row`,
    `trajectory/layout.test.tsx::shows the whole step title on hover and keeps its clock time`,
    `::shows the whole current plan entry on hover`,
    `::shows the whole subagent link on hover and in its accessible name`
    (paths under `ui/src/features/sessions/`).
    Find reports when older turns are unloaded and loads them on request
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::finds the text of the loaded turns and the loaded steps`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::finds the shown prompt of a daemon turn, not its seat brief`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::shows the warnings and the compaction of a closed turn from its notices, and reads no steps for them`).
99g. The console expands into a modal and collapses back. Expand, collapse and a change of tab each
    mount a new pane. The console keeps the draft, the scroll place and
    whether it follows, and the open folds of each session, in memory and per
    daemon address and session (`console/console-view-state.ts`). The open
    folds are the turns', the runs', the plans', the groups' and the step
    details'. The console also keeps the steps that each open run read, so a
    new pane draws an open run at once. Another session or another daemon starts
    with its own, and a browser restart forgets them. A new pane reads them
    back, and each console on screen holds one stream
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::brings back each open run, group and step detail through expand and collapse`,
    `ui/src/features/sessions/trajectory/transcript-restore.browser.test.tsx::puts back the top block at its offset, Jump to latest and New output in a pane mounted again, through Expand and Collapse`,
    `::keeps the place of each session through a change of session in the same pane`),
    (`ui/src/features/sessions/console/composer.test.tsx::brings a session's draft back after the console is unmounted`,
    `::keeps each daemon's and each session's state apart`,
    `::keeps a named host's state when its address changes, and gives the host's reason while it is down`),
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::keeps the draft, the scroll place and the open folds through expand and collapse`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::keeps the draft, the scroll place and the open folds through a change of tab`).
99h. Show and restore. A first open of a console shows the end and follows.
    A return in the same app run puts back the state that the reader left:
    the follow at the end, or the same block at the top at its offset, with
    `Jump to latest` and its mark. This holds for a change of session, a
    change of subagent tab, Expand, Collapse, a change of the panel's tab
    and a hidden tab. Each session and each subagent tab has its own state,
    in memory only (`console/console-view-state.ts`). A pane mounted again
    reads the older turns back to the oldest turn the console had loaded,
    and the open folds read their step ranges again, so the block that held
    the place is drawn again. Until it is drawn, the scroll offset holds
    (`ui/src/features/sessions/trajectory/transcript-restore.browser.test.tsx::shows the end and follows on the first open of a console`,
    `::puts back the follow at the end in a pane mounted again`,
    `::puts back the top block at its offset, Jump to latest and New output in a pane mounted again, through Expand and Collapse`,
    `::keeps the place of each session through a change of session in the same pane`,
    `ui/src/features/sessions/trajectory/console-tabs.browser.test.tsx::keeps one place for each tab`,
    `::follows the end of a tab at its end, and sends the input to the session from a tab`,
    `::puts the place of a tab back in a pane mounted again`,
    `ui/src/features/sessions/trajectory/console-state.test.tsx::loads back to the oldest turn it had loaded in a new pane, and puts the reader's place back`,
    `::reads back the earlier rows of an open fold in a new pane, and puts the place back`).

99i. A strip of links shows under the transcript, above the plan line
    (`trajectory/subagent-strip.tsx`, 008, rule 53). It links `main` first,
    then each subagent that runs now and each subagent of the newest turn,
    in the order the daemon gave, each with its state icon (rule 112) and its
    title. Where no subagent qualifies, it links the newest subagent, so a
    subagent stays in reach. A session with no subagent shows no strip. A
    link opens its subagent as a tab of the transcript region (rule 89b).
    The open tab, `main` included, is in brackets, reversed, and has
    `aria-current`. The open subagent stays in the strip even after it stops
    qualifying. An older subagent is reached from its summary row in `main`
    (rule 106)
    (`ui/src/features/sessions/trajectory/console-state.test.tsx::links main, each running subagent and each subagent of the newest turn under the transcript, and opens one as a tab`,
    `::links main and the newest subagent where none qualifies, and shows no strip in a session with no subagent`,
    `ui/src/features/sessions/trajectory/layout.test.tsx::shows the whole subagent link on hover and in its accessible name`).
#### What the console of events had and the turn console does not

These behaviors of the console of events (rules 21 to 24i before this
change) end. Each has the place that now serves its need.

- A bar of views for a subagent, and a view of one child: the subagent is a
  summary row that opens its tab (rule 106), and the strip of rule 99i
  links main and the subagents. The `main` lines per child announcement and
  end end.
- Escape cancelling a running child that may be cancelled: Escape cancels
  the running turn, or shows main from a subagent tab (rules 95 and 108). A
  child is cancelled from the Cancel control of its row, where `can_cancel`
  is true (rule 106).
- Runs of activity rows cut to their last 3 under `Show N earlier`, and the
  per-run choice kept in the view state: the running turn shows its last 3
  steps, and an open fold shows the steps read, with `Show N earlier`
  (rules 91 and 92).
- Selecting a tool or permission row to read its details beside the
  conversation, and the `Pending request` control: a step opens under its
  row (rules 100 to 105). A pending permission draws its picker under its
  call (rule 93), and the waiting row shows it while it is out of view
  (rule 89d).
- Folds of single thoughts and answered questions by block id, and a footer of
  keys: a turn's fold is the one fold, and the status row shows the state.
- Rows for `agent_request` events, `kind · summary` rows for unknown kinds and
  system notes drawn from raw events: the trajectory holds typed steps
  (040), and a `note` step is a row of the open fold (rule 99c).
- The command list read from `available_commands_update` events, and the
  older pages read from `GET /v1/events`: the commands come from the
  session state, and older turns from the trajectory route (rules 95 and 96).

### A step in place

A step of the turn console opens under its row, and shows its detail by its
kind. `trajectory/step-detail.tsx` draws the row and the detail,
`trajectory/step-row.tsx` the row, `trajectory/content-blocks.tsx` the
content blocks that are not text.

100. A step row is a button with a chevron and `aria-expanded`. A click, Enter or Space
     opens the detail of the step under the row, and the same action closes
     it. A click in an open detail closes nothing
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::closes nothing on a click in an open body, and closes on a click of the head row`). The rows of an open run, the steps under a closed run and the
     errors of a turn's `attention` all open this way. The open detail has no
     set height and no scroll of its own: it grows with its content, and only
     the transcript scrolls
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::opens a step under its row on a click, Enter or Space, with no scroll of its own, and closes it the same way`).
     A long text shows a part of its lines, as the terminal console does
     (008, rule 51): an output keeps its last 12 lines, and any other text,
     a diff, a file and the raw JSON included, keeps its first 24. A control
     under the part (above it, for an output) names the lines it left out,
     as `Show N lines more` or `Show N lines before`, and shows the text
     whole in place. Copy
     copies the whole text, shown or not. A long permission or question text
     folds the same way. A one-time headless browser probe of the built app on
     2026-11-29, at viewports of 1400 by 800 and 700 by 700 CSS pixels, opened
     a command with 60 lines of output and a 300-character line, and a
     permission with a 40-line question: each open detail had `overflow-y` of
     `visible` and a content height equal to its box (404 and 388 pixels), had
     no sideways overflow, and showed `Show 49 lines before` and
     `Show 16 lines more`. The tests read the lines drawn, not the layout
     (`::folds a long output to its last 12 lines and shows the whole of it in place`,
     `::folds a long file to its first 24 lines, shows the rest in place, and keeps Copy whole`,
     `::folds a long permission question to its first 24 lines and shows the rest in place`,
     `::keeps Copy whole on a fenced block that a folded result cuts`,
     `::keeps Copy whole on a fenced block in a blockquote that a folded result cuts`,
     `::copies the selected block and preserves redirection in a folded result`).

101. The detail of a tool call is read from
     `GET /v1/sessions/{id}/trajectory/items/{item_id}` and draws by its
     `type`. A `command` shows the command and its output, with the working
     directory, the exit code and the signal that ended it. Where the output
     was cut, its section reads `output (its end)`. A call of another kind
     that ran in a terminal shows its detail, then its `terminal` as a
     command shows. A `diff` shows each file in the task diff
     viewer (`features/tasks/diff-editor.tsx`), with its line numbers and the
     colours of its language. A `file` shows the text read with its language
     and its line numbers from `line`. A `search` and a `fetch` show the query
     or the URL, and the result. A `generic` detail shows its content blocks,
     drawn by rule 118
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::draws a command as its command and its output`,
     `::names the signal that ended a command and says that its output was cut`,
     `::draws the terminal of a call under its own detail`,
     `::draws an edit as a diff with line numbers and language colours`,
     `::draws a read as the file with its language and its line numbers`,
     `::draws a search and a fetch as the query or the URL, and the result`).
102. The control of a detail, `Raw`, comes first and its content
     second, so it is in reach with no scroll through its content. The
     probe of rule 100 measured it 4 pixels below the top of the
     detail at both viewports, with 60 lines of output under it. Each code
     section is a `CodeBlock` under one frame of its own, never a frame in a
     frame, with its name and its language. `Copy` in a section copies the
     content of that section
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::copies the content of a section`,
     `::puts Raw before the content`).
103. `Raw` is a toggle with `aria-pressed`. It reads the detail again with
     `raw=true` and shows the raw input and the raw output as JSON. The
     detail reads without `raw` until then, and no raw output shows without
     it; an open generic call reads `raw=true` for its input (rule 118)
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::shows the raw input and the raw output only behind Raw`).
104. An image block shows inline, in the answer of a turn and in a detail.
     An audio block, a resource and a resource link show as a labelled row
     with a link. A block with bytes links to its `blob` path on the host's
     daemon (040)
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::shows an image inline in a message and in a detail, and audio and resources as labelled rows with a link`).
105. The detail of a tool call is read again at each new `detail_rev` of
     its step, so an open step of a running call shows new progress in
     place. The store keeps the live version of each step of a subagent's
     lane (`children`), which a snapshot drops, and a subagent tab shows it
     over the lane it read (rule 106)
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::reads the detail of an open running call again at each new detail_rev`,
     `::shows the new progress of a subagent's running call in its tab`,
     `ui/src/features/sessions/trajectory/store.test.ts::keeps the live version of each step of a subagent's lane, and a snapshot drops them`).
106. In a transcript, a subagent step is one summary row: its state, the
     subagent mark `↳`, its title, its task, its step count and its time
     (008, rule 53). It does not open in place: a click opens the tab of the
     subagent (rule 89b), which reads its lane with
     `GET /v1/sessions/{id}/trajectory?subagent=<id>` and shows the live steps
     of the lane (`children`) over what it read, so a running call of a
     subagent shows new progress. The tab reads the lane again at each live
     step of the lane and at each change of the subagent's state, end or
     activity, as the stream holds it now. A snapshot of the stream that
     drops the live steps therefore never brings back a read from before
     the lane's first step, and the subagent's last answer stays in its tab.
     Where `can_cancel` is true, the row has a
     Cancel control that posts `{"subagent_id"}` to
     `POST /v1/sessions/{id}/console/cancel`. Where it is false, the row has
     none
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::draws a subagent step as one summary row that opens its tab, and cancels it`,
     `::offers no cancel on a subagent the agent does not let cancel`,
     `::shows the new progress of a subagent's running call in its tab`,
     `ui/src/features/sessions/trajectory/console-state.test.tsx::opens a subagent row in the transcript and keeps its content during a live read`,
     `::reads a subagent tab again after a new snapshot, not the read from before its first step`).
107. Removed: the console has no `Open` and no full view of a step. A step
     shows its detail under its row (rule 100), and a long text shows whole
     in place from its fold control
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::puts Raw before the content`).
107a. Removed: the console has no drawer of a step.
107b. While the Console tab of a session shows, only the transcript scrolls:
     the pane body does not. The session view clips what it holds, and the
     transcript takes the height that is left. On the Agent activity tab the
     pane body scrolls as before. The Plan tab fills the pane as the console
     does (046 rule 44). A probe of the built app on 2026-11-29, with
     the blocked banner and the facts, at a window 330 pixels high,
     measured the pane body at 170 pixels high with a content height of 220
     pixels before the change (it scrolled), and 170 and 170 after. At 260
     pixels high it measured 100 against 220 before, and 100 against 100
     after. At 800 pixels high the pane body did not scroll in either build,
     and the transcript scrolled alone. The test reads the classes of the
     session view
     (`ui/src/features/sessions/trajectory/console-state.test.tsx::lets only the transcript scroll while the Console tab shows, and the pane body scroll on the activity tab`).
107c. A long line of text in an agent-activity payload or in a Markdown block
     that has no fence wraps inside its block. An activity payload is one
     block that scrolls sideways where a token has no break
     (`ui/src/features/sessions/session-activity.test.tsx::wraps a long line of an event payload inside its own block, which scrolls sideways beyond it`,
     `ui/src/features/sessions/trajectory/step-detail.test.tsx::wraps a long line of a Markdown fallback block`).
     A probe of the built app on 2026-11-29 found the detail of a step 388
     pixels high with no sideways overflow, beside an output line of 300
     characters and no break. It opened a fetch result in Markdown with an
     indented block of a 600-character token and a 60-phrase line, at 1400
     and 700 pixels wide: the block's text had `white-space` of `pre-wrap`
     and was 457 and 581 pixels wide with no sideways overflow, inside a
     frame of 477 and 601 pixels. It also opened an activity payload holding a
     600-character token with no break and a 120-word line, at 1400 and 700
     pixels wide: the block had `overflow-x` of `auto` and its text
     `white-space` of `pre-wrap`; its text was 525 and 649 pixels wide in a
     block of 543 and 667, so no line left the block, and the block ended at
     1384 and 684 pixels, inside the viewport.
108. Escape in a subagent tab shows main (rule 89b), and cancels nothing.
     Escape elsewhere in the console still cancels the running turn (rule 95)
     (`ui/src/features/sessions/trajectory/console-state.test.tsx::links main, each running subagent and each subagent of the newest turn under the transcript, and opens one as a tab`,
     `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::cancels a running turn with Stop and with Escape`).
109. The step detail uses the app's tokens alone, as rule
     98 says of the whole turn console
     (`ui/src/features/sessions/trajectory/tokens.test.ts::names no fixed colour in any source of the turn console`).

110. Every tab trigger shows an icon before its word. One tab concept has one
    icon in the whole app, kept in `ui/src/lib/tab-icons.tsx`: Description,
    History, Diff, Tasks, Sessions, Console, Agent activity, Pull requests,
    Issues, Learned, AI, Plan, Write, Preview, and the goals board's Active, All and
    Finished, and the settings dialog's Connection, Display, Updates, Terminal, Webhook
    tunnel and Diagnostics. Sessions is the same icon in the task, goal and pull request
    panes. A tab the sidebar also names has the sidebar's icon: Sessions and
    Forge's Pull requests. The agents screen's tabs show the agent's own icon.
    The goals board's status filter is the same `Tabs` component as the panes.
    In a pane narrower than 26rem (the `pane` container of the pane body: a
    docked pane of 24rem to about 28rem) the word leaves the layout: the tab
    shows its icon and its count, its accessible name is the word alone (a count is not part of it), and
    the word is its tooltip. The tooltip opens only while the word is hidden.
    A tab outside a pane never narrows. A browser probe at pane widths from 22
    to 34rem found the word at 1px up to 24.9rem and at its full width from
    27.9rem, with no overflow of the tab list in either state
    (`ui/src/components/ui/tabs.test.tsx::draws the icon before the word, keeps the word as the name, and keeps the count`;
    `::names the word in a tooltip when the word is hidden`;
    `::hides the word in a narrow pane and keeps it otherwise`;
    `ui/src/components/pane-tabs.test.tsx::names each task pane tab by its word and draws its icon, count included`;
    `::names each goal pane tab by its word and draws its icon, count included`;
    `::names each pull request pane tab by its word and draws its icon`;
    `::names each session pane tab by its word and draws its icon`;
    `ui/src/features/agents/agents-page.test.tsx::counts each agent's catalog on its tab`;
    `ui/src/components/ui/tabs.test.tsx::gives each tab concept one icon, on every screen that has the tab`;
    `::uses the sidebar's icon for a tab the sidebar names`;
    `::shows an icon on the Forge, Permissions and markdown tabs`;
    `ui/src/features/goals/goals-list-page.test.tsx::leaves every status tab unselected for a custom selection`).
111. An action is an icon-only button with a tooltip, built from one
     component, `IconButton` (`ui/src/components/icon-button.tsx`). It takes an
     icon and a label. The label is the tooltip and the accessible name. A
     tooltip of its own may add to the name, and a `mark` is a dot with text
     for a screen reader. It is a `Button`: it keeps `aria-pressed`, `pending`
     and `disabled`.
     - Each menu trigger of a panel (More goal actions, More task actions,
       More session actions, More pull request actions) uses it. The actions of
       the panel are in that menu (rule 149). Complete goal, Cancel goal,
       Delete goal, Cancel task and Kill session keep their confirmation.
       The task menu explains what a retry keeps.
     - The attention block shows its open action (in the drawer) and Dismiss,
       and the attention strip shows View all and Retry, as icon buttons.
     - The step detail shows `Raw`, which keeps `aria-pressed`. The
       console shows Retry and Edit of a failed prompt, and `Jump to latest`,
       which carries a mark `New output` while output is unread.
     - The header shows Settings and the sidebar toggle. It has no Search,
       theme or host control: the palette opens on its chord, and Settings
       holds the other two. The composer's plus and Send use it.
     - The settings dialog shows `Retry connection` and `Reset to default` as
       icon buttons in its Connection section. `Save address` and `Close`, the
       one button of the footer, keep their words.
     - A tooltip opened by focus never keeps the pane open: Escape on an icon
       button of the pane still closes the pane
       (`ui/src/components/pane-focus.test.tsx::returns focus to the board opener after closing the replacement goal breadcrumb`).
     - Tabs, state pills and buttons that submit a form or a dialog stay as
       they are. Step rows, turn lines and turn headers show icons by rule 112
       (`ui/src/components/icon-button.test.tsx::names the button by its label and draws no text`,
       `::shows the label as the tooltip when the button takes focus`,
       `::shows a tooltip of its own without changing the accessible name`,
       `::shows a mark only when it has one`,
       `::keeps its pressed state and click`;
       `ui/src/features/goals/goal-action-icons.test.tsx::draws every action of an active goal in the menu, and none as an icon`,
       `::draws Delete goal in the menu of a stopped goal`,
       `::opens the new task form from the menu of the goal panel, and gives the focus back to it`,
       `::draws New task as an icon-only button in the empty task list`,
       `::draws More task actions as an icon-only button`,
       `::draws every action of a session that is %s in the menu, and none as an icon`;
       `ui/src/features/sessions/session-actions.test.tsx::asks before Kill session, and gives the focus back to the menu`;
       `ui/src/features/tasks/task-action-feedback.test.tsx::explains what Retry task keeps in the menu`;
       `ui/src/components/app-shell.test.tsx::keeps Search, the theme and the host out of the header, and opens the palette on its chord`;
       `ui/src/components/settings-dialog.test.tsx::keeps the footer to Close alone`,
       `::resets only the daemon URL draft from the button beside the field`;
       `ui/src/features/goals/attention-blocks.test.tsx::draws the content of a drawer row: summary, action, age, links, target and Dismiss`;
       `ui/src/features/sessions/trajectory/transcript-restore.browser.test.tsx::shows Jump to latest while the view does not follow, and New output once the agent writes`;
       `ui/src/features/sessions/trajectory/step-detail.test.tsx::shows the raw input and the raw output only behind Raw`).
112. The turn console shows its rows with the design of the terminal
     console (008, rule 59): icons, groups and line counts.
     - A step row shows a state icon, then a kind icon, then its title and
       subject. The state word and the kind word are the tooltips of the
       icons, and stay in the accessible name of the row. A tool call has the
       icon of its kind, and a kind with no icon has one fallback icon
       (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::shows the state and the kind of a step row as icons, with their words as names and tooltips`).
     - A state has the icon and the colour that the board gives the same
       state: running is in progress, completed is finished, and failed,
       cancelled and pending are the same words
       (`::shows a step state with the icon and the colour the board gives the same state`).
     - Consecutive tool steps of kind `read` or `search` in one turn show as
       one group row (`trajectory/step-groups.ts`). The group row shows the
       subject of each step, else its title, cut to the width. A group of one
       kind has the icon of that kind, and a group of both kinds has a group
       icon. A step of another kind ends a group, and a group of one step is
       a normal step row. Each run groups its own steps (rule 91). A browser probe of a session panel at viewports
       of 1400, 900 and 640 CSS pixels found the subjects cut with an
       ellipsis inside the group row, and each row one line of 28 pixels (rule 112a)
       (`::folds consecutive read and search steps into one group row of their subjects`,
       `::gives a group of one kind the icon of that kind`).
     - The state of a group is running while a step in it runs, failed if a
       step in it failed, and completed in all other cases
       (`::shows a group as running while a step runs, failed if a step failed, and completed otherwise`).
     - A group row is a disclosure with `aria-expanded`. A click opens the
       group and shows its steps as rows, and each of those rows opens its
       detail as rule 100 says
       (`::opens a group row to its steps, and each opens its detail`).
     - An edit step row shows its subject and `+N -N` from `diff_stat`, in
       the diff colours, when the step carries one
       (`::shows the subject of an edit row and the lines it added and removed`).
     - A tool step row ends with its tail, in one column at the right edge:
       the mark of an answered permission (rule 99d), the diff counts, then
       the step count and the duration (008, rule 59).

112a. The transcript is easy to read and to click at the same font, text size
    and line height. Only gaps and padding change.
    - One gap of 8 CSS pixels separates each two blocks of a turn: messages,
      questions, run handles, notices, an open run handle and its steps, the
      step rows of a run and the rows of a group. An open detail has the same 8 pixels before it, from its
      row, and after it, from the next row. All blocks of a turn
      start at one left edge, and a notice has no indent. Each turn,
      the first included, starts with its divider (rule 90)
      (`ui/src/features/sessions/trajectory/layout.test.tsx::separates the blocks of a turn by one gap, at one left edge, under a divider on each turn`,
      `::spaces the step rows of a run by the one gap of a turn`,
      `::puts the one gap between an open run handle and its steps`,
      `::draws no list under a closed run, whatever its calls do, so it adds no gap`,
      `::draws the description and the hint of a command at the full muted colour`).
    - A row that opens a block is a button of at least 28 CSS pixels, from
      its padding, across the full width: a step row, a group row, a plan
      row and a run handle. Each has a hover state and a focus ring
      (`ui/src/features/sessions/trajectory/layout.test.tsx::gives a step row, a group row, a run handle and a plan row one height, width, hover and focus ring`).
    - A row that opens a block has one chevron. A row that opens nothing has
      none (`ui/src/features/sessions/trajectory/layout.test.tsx::draws one chevron on a row that opens a block, and none on a row that opens nothing`).
    - Faint text draws at the full muted colour: code line numbers, option
      numbers, command hints and descriptions, and captions. No opacity or
      alpha lowers them
      (`ui/src/features/sessions/trajectory/layout.test.tsx::draws option numbers and code line numbers at the full muted colour`,
      `::draws the description and the hint of a command at the full muted colour`).
    - Probe (2026-11-29, headless Chromium on the built app, a session
      panel over a stand-in daemon, viewports of 1400, 900 and 640 CSS
      pixels): each head row measured 28 pixels high and the full width of
      the transcript, each with one chevron; each two blocks, each two step rows of an open run, and an open run
      handle and its first row, were 8 pixels apart; an open detail was 8 pixels from its row and 8 pixels from the next row; all blocks of the
      turn had one left edge; a click in an open body left it open; a run
      of thoughts read Thinking. That probe was before rule 90 gave the first
      turn its divider.

113. A block that depends on remote data shows a Skeleton until the data resolves.
     It never presents a local default as the remote answer.
     This includes host controls, notes, table cells, forms, labels and colours.

114. Display untrusted prose between `<<<untrusted>>>` and `<<<end untrusted>>>`
     with a highlight and a tooltip on hover and keyboard focus. Hide the markers.
     Preserve Markdown formatting and literal markers in code. An open marker
     highlights through the current end of streamed text. Whole prompts
     retain the highlight. Stored text, input, copy, export and raw data stay unchanged.
117. Multi-host lists follow rule 113 until the hosts list and every read host answer or fail.
     They retain arrived rows and append skeleton rows while other hosts load.
     Empty states and counts wait for all answers. The board keeps its task count unresolved.
     It withholds far task copies until daemon identities resolve.
     Attention counts wait for all hosts. Session titles show skeletons while goals and tasks load.
     Agents retain skeleton tabs for pending hosts and hide unresolved model counts in Refresh.
     Issues wait for every host's repositories. The host coverage line from rule 80 stays.

115. Source-host resolution distinguishes pending identities from an unknown source, following rule 113.
     Task panels, rows and cards show a Skeleton while hosts or identities load.
     Session details show a Skeleton while the source loads.
     Unknown-source messages appear only after resolution.
     Task breadcrumbs show a Skeleton while the goal loads.

116. Forms and pull request controls follow rule 113.
     The tunnel switch and webhook mode wait for the tunnel query.
     Repository and workflow fields wait for their catalogs.
     Task steps, repository and dependency options wait for goal detail and their own queries.
     Learned-permission repository filters wait for repository names.
     Dependency summaries and the pin catalog show Skeletons while their queries load.
     A failed dependency query shows an unknown cause and marks the dependency as not loaded.
     A recorded task status and reason stay visible while dependencies load.
     A failed tunnel query ends the webhook Skeleton with an unknown mode.
     A repository whose webhook is off shows polling without the tunnel.
     The pin catalog Skeleton also shows while a search waits for the catalog.
     Pull request Refresh and repository labels wait for repositories and tunnel state, as applicable.
     Review targets wait for the other hosts' repositories.
     Review and babysit controls show Skeletons until every host answers or fails.

118. The console draws each text by its kind. A text that parses whole as
     JSON, a scalar too, draws indented and coloured, as a `json`
     `CodeBlock`: a generic tool call's output, a fetch's result and an
     activity payload. A text with an untrusted marker is never JSON, so
     it keeps rule 114's highlight, and a payload with one hides the
     markers and highlights the text between them. Code inside untrusted
     prose keeps the highlight too. A note, an error, its diagnosis, a
     compaction error and the permission question, in a step and in its
     card, draw as Markdown. Generic output and fetch output that are not
     JSON draw as Markdown. Command output and search results stay plain
     and exact. An open generic call shows its input as coloured JSON above
     its output, also when its content is empty, read with `raw=true`; its raw output shows only behind
     `Raw`, which still shows the source text (rule 103). The task summary
     draws the task reason as Markdown, as the task history does
     (`ui/src/lib/whole-json.test.ts::draws a JSON scalar as JSON`,
     `::keeps the source digits of a number JavaScript cannot hold`,
     `::indents a text that parses whole as a JSON object or array`,
     `::leaves prose, partial JSON and untrusted text alone`,
     `ui/src/features/sessions/trajectory/step-detail.test.tsx::draws output that parses whole as JSON indented and coloured, and the rest as Markdown`,
     `::keeps command output and search results plain and exact`,
     `::shows the input of an open generic call as JSON above its output, and Raw still shows the source`,
     `::draws an error as Markdown, and keeps the untrusted highlight`,
     `::draws a JSON scalar as JSON, and a call with an input and no content as its input`,
     `::keeps the untrusted highlight in the input of a generic call, with the markers hidden`,
     `ui/src/features/sessions/trajectory/text-kinds.test.tsx::draws a note as Markdown`,
     `::draws an error and its diagnosis as Markdown`,
     `::draws the error of a compaction as Markdown`,
     `::draws the permission question as Markdown, in its step and in its card`,
     `::draws the permission question as Markdown when it equals the tool title`,
     `::keeps the highlight of untrusted text in inline and fenced code`,
     `ui/src/features/sessions/session-activity.test.tsx::draws an event payload as indented, coloured JSON`,
     `::keeps the untrusted highlight in an event payload, with the markers hidden`,
     `ui/src/features/tasks/task-panel.test.tsx::draws the task reason in the summary as Markdown`).
119. The app shows each host's load and hold from the host row the daemon
    sends (`HostDto.stats`, `pressure`, `held` and `held_reason`, 037), with
    no read of its own: `host_updated` repaints it through `dispatch.ts`.
    - The Hosts table has a Load column after State. A host with stats shows
      three slim meters, labelled "CPU", "Mem" and "Disk" (CPU, Memory and
      Disk used). While its `pressure` level is `ok` each meter has its own
      colour: blue CPU, violet Memory, teal Disk. At `warn` it turns amber,
      and at `hold` red. A hover card on the cell, opened by hover or focus,
      gives the values as sampled, each number to at most one decimal: CPU %,
      load per core with the core count, memory used (percent and bytes) and
      total, swap used, disk free and total, each byte count also in full,
      and the sample time. A host with
      `null` stats shows no meters and a muted "No data".
    - The State cell of a held host also shows a red "Held" pill, whose hint
      and accessible name give the reason (rule 52c).
    - Every list of hosts in a dialog, a drawer or a popover shows a host in
      one format. The first line has its name, its pressure dot, which is one
      dot in the colour of the worst level, and a red "Held" badge while it
      is held. The summary line is under it, for example
      "CPU 40% · Mem 72% · Disk 120 GB free". A held host then shows the note
      "New work waits: <reason>", and a host the app cannot reach shows
      "Not reachable: <reason>". A host with no stats shows no dot and no
      summary line.
    - `HostOption` draws this format. `HostSelect` is the one select over
      hosts: the New dialog (rule 146), "Move to host" (rule 129), the
      daemon logs drawer (rule 71), the host filter of the models table and
      the update target in Settings (rule 81a) use it. The host column of the
      model picker (rule 14) draws `HostOption` too. The host picker
      shows the same marks and lines beside its state line (rule 55).
    - No line of a host is cut. The list of a `HostSelect` is as wide as its
      rows need, up to 22rem and the window, however narrow its trigger is.
      A longer line wraps, and the summary wraps only between two facts. The
      trigger is one line, with the icon and the name.
    - A held host stays selectable in each of them. "Move to host" also keeps
      each `ready` host selectable that only the app cannot reach, such as
      one with a socket path.
    - A task card, and a board row's description, show the task's `reason`
      while the task has not ended, for example "Waiting: host over capacity
      (memory 92 %)": a task that waits on a held host says why. The reason
      of a failed or cancelled task stays in its badge hint.
    (`ui/src/features/hosts/host-load.test.tsx::shows CPU, Memory and Disk used as three labelled meters in the Load column`,
    `::colours each meter by its metric while ok, and amber at warn and red at hold`,
    `::gives CPU, Memory and Disk used three different colours while each is ok`,
    `::shows the values of a sample with at most one decimal and the full byte counts in a hover card`,
    `::shows no meters and a muted No data for a host with null stats`,
    `::shows a red Held pill with the reason of a held host in its name and its hint, and none otherwise`,
    `::repaints the meters and the Held pill from host_updated, with no new read`,
    `::draws one pressure dot of the worst level and the summary line of each host in the host picker`,
    `::keeps a held host selectable in the host picker, with the note that new work waits`,
    `ui/src/features/new/new-dialog-hosts.test.tsx::shows the load of each host in the list, and keeps a held host selectable`,
    `ui/src/features/tasks/move-task.test.tsx::shows the load of each host and that one is held in the picker, and only the name once picked`,
    `::offers a ready host the daemon reaches through a socket, and posts it`,
    `ui/src/features/system/daemon-logs-drawer.test.tsx::shows the load of each host of the drawer's host select, and that one is held`,
    `ui/src/features/forge/forge-hosts.test.tsx::shows the load of each host and that one is held in the model picker of Start %s`,
    `ui/src/features/models/model-table.test.tsx::shows the load of each host of the host filter, and that one is held`,
    `ui/src/components/release-updates.test.tsx::checks a named SSH host through the connected daemon, from a list with its load and that it is held`,
    in Chromium and WebKit,
    `ui/src/features/new/new-dialog.browser.test.tsx::shows the load and the hold of a host whole in the host list of a %s, at the narrowest window`,
    `::shows the load and the hold of a host whole in the host column of the model picker`,
    `ui/src/features/hosts/host-picker.browser.test.tsx::shows a long host name, its Held badge and its wait reason whole, at the narrowest board`,
    `ui/src/features/tasks/task-card.test.tsx::shows why a task waits on a held host, in the daemon's words`,
    `::shows no wait line for a task that has not been held`,
    `::keeps the reason of a failed task in the badge hint, not on a wait line`,
    `ui/src/features/goals/goal-board.test.tsx::gives the row of a task held by a host over capacity the daemon's wait reason in its description`).

#### The keys, the transcript top, and wide diffs

120. The console has the two zones of 008, rule 43: the input and the
     transcript. The transcript is one tab stop, and Tab keeps the
     browser's focus order. Escape from an idle, empty input gives the keys
     to the transcript, and Escape there gives them back to the input. A
     typed character in the transcript goes to the input. PgUp and PgDn move
     the transcript by one view height in each zone, through the scroll of
     rule 96a, and End in an empty input returns the view to follow. Text
     composition owns its keys: an Enter that ends a composition sends no
     prompt
     (`ui/src/features/sessions/trajectory/console-keys.test.tsx::gives the keys to the transcript on Escape from an idle empty input, and back on Escape`,
     `::leaves Tab to the browser: the transcript is one tab stop and Tab never moves between zones itself`,
     `::sends a typed character in the transcript zone to the input`,
     `::sends no prompt on an Enter that ends a text composition`,
     `ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::keeps the browser's focus order: Shift+Tab reaches the transcript, Tab walks on to the input, and Escape moves between the zones`,
     `::moves the transcript by one view height with PgUp and PgDn from the input and from the transcript`,
     `::returns the view to follow on End in an empty input, and moves the caret only in an input with text`).
121. In the transcript, a cursor moves through the items of rule 89f, as 008,
     rule 45 states: Up, Down, `j` and `k` move it, Home and End go to the
     first and the newest item, and End follows. It starts on the newest
     item. Enter and Right open the item in place, and Left closes it, or
     goes to its run. A click on an item moves the cursor to it. A cursor
     move shows its item in view, with the least move, and stops the follow
     (rule 96b)
     (`ui/src/features/sessions/trajectory/console-keys.test.tsx::moves the cursor through the items with Down, Up, j and k, from the newest item the keys come with`,
     `::opens the item at the cursor with Enter and Right, and closes it with Left`,
     `ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::shows in view each item a cursor move lands on`).
122. `r` shows the raw view of the call at the cursor, and `y` copies the
     item at the cursor: the source text of a prompt, a message or a
     question, else the text as drawn
     (`ui/src/features/sessions/trajectory/console-keys.test.tsx::shows the raw view of the call at the cursor with r`,
     `::copies the text of the message at the cursor with y`).
123. In the input, Up and Down move through the rows of the box first. At
     the first row, Up moves back through the prompt history, the prompts of
     the loaded turns and the prompts sent here. At the last row, Down moves
     forward, and after the newest prompt the draft comes back. A request
     that the cursor lands on becomes live (rule 89c): by a move, by a click,
     where the cursor starts when the transcript takes the keys, and where it
     moves when its item goes. The guards of
     rule 89e hold for each key: with two requests waiting, a key of the
     input answers neither
     (`ui/src/features/sessions/trajectory/console-keys.test.tsx::walks the prompt history with Up and Down once the caret is on the first or the last row, and brings the draft back`,
     `::makes the request the cursor lands on live, and the input's keys then answer nothing while two wait`,
     `::makes the request live that the cursor goes to on End when the transcript takes the keys`).
124. `?` in the transcript or in an empty input, and a click on `? keys` in
     status row 1, open one overlay that lists every key by zone
     (`trajectory/console-keys.ts`). In an input with text, `?` is typed.
     `ui/README.md` lists the same keys in the same order. The cheat sheet
     of the app (`SHORTCUT_HELP`) names the overlay, and after the app's
     chords lists the same keys under one heading for each zone
     (`ui/src/features/sessions/trajectory/console-keys.test.tsx::opens the key overlay with ? from the transcript zone and from an empty input, and types it into a box with text`,
     `` ::shows `? keys` in status row 1 and opens the overlay on a click ``,
     `ui/src/features/sessions/trajectory/console-keys-docs.test.ts::lists in the README each key of the overlay, zone by zone, in its order`,
     `::names the console's overlay in the cheat sheet and in the README's chord table`,
     `::lists in the cheat sheet each key of the overlay, zone by zone, in its order`,
     `ui/src/components/keyboard-shortcuts-dialog.test.tsx::lists every key of a session's console, zone by zone, as the console's ? overlay does`).
125. Nothing covers the top of the transcript. A turn's prompt row scrolls
     away with its turn, and the first row of the view is the row of the
     transcript there. The block held at the top (rule 96e) and a block that a
     reveal shows sit at the top of the view
     (`ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::draws nothing over the top of the transcript: a turn's prompt row scrolls away with its turn`,
     `::shows in view each item a cursor move lands on`).
126. The previous-prompt and next-prompt controls of the header, and
     Alt+PgUp and Alt+PgDn, show the start of the previous or the next
     prompt from the place in view
     (`ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::jumps to the previous prompt and the next prompt with Alt+PgUp, Alt+PgDn and the header controls`).
127. On a pane at least 48rem wide, an edit shows its old and new lines side
     by side, each change run paired with the run that replaces it. A
     narrower pane shows the one-column diff of rule 101. A click on an image
     opens it at full size in a dialog, and Escape closes it. An image that
     opens does not move the scroll place, and a diff that opens keeps its
     head in place (rule 96g)
     (`ui/src/features/sessions/trajectory/step-detail.test.tsx::offers both sides of an edit on a wide pane`,
     `ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::shows an edit in one column on a narrow pane, and its two sides next to each other on a wide one`,
     `ui/src/features/sessions/trajectory/console-keys.test.tsx::opens an image at full size and closes it with Escape`,
     `ui/src/features/sessions/trajectory/console-keys.browser.test.tsx::keeps the scroll place when an image opens at full size and closes`).

128. Removed with the watchdog; the number is not reused.
129. Task actions. The task card, the task row and the task panel each have a
     button "More task actions" that opens the shared menu
     (`ui/src/features/tasks/task-actions.tsx`). Edit task appears for pending
     and ready tasks. Retry task appears for failed tasks, explains that retry
     keeps the branch and worktree, and disables while the request is pending.
     Cancel task appears when the task can be cancelled and opens a confirmation.
     Each action uses the daemon that supplied the task. The panel groups these
     actions in the menu. In the panel, the menu starts with Open console and
     Copy diff command. Open console does what "Open
     console" does in rule 64, on the host of the task. Copy diff command
     copies `ariadne task diff <id>`, with `--host NAME` for a named host. The
     panel heading copies the task id from one button, with no menu beside the
     id. On the Active board, cancellation waits for the daemon
     response before the row can leave the list. The dialog stays open during
     the request and shows a refusal. Success reports the daemon's result.
     Attention block updates keep an open task dialog on a standalone row.
     Move to host is always listed. On the card and the row the
     button is outside the link and takes no tab stop; the panel is the
     keyboard route. Move to host is enabled only for a task that is pending,
     ready or failed and has no agent with a live session (`running` of its row).
     It opens a dialog with the host picker of rule 87, with its pressure dots
     and load lines. "Automatic" is the first choice and the one the dialog
     opens on. The `ready` hosts follow it, from `GET /v1/hosts` of the daemon
     the task was read from, and that daemon's `host_updated` and
     `host_deleted` patch them. On a named host's list, `local` is that host,
     and the dialog says so. A failed read of the list shows its error with
     Retry, and leaves "Automatic". "Move" sends `POST /v1/tasks/{id}/move` to the daemon
     the task was read from, with `{"host": <name>}` for a picked host and
     `{}` for "Automatic". The move is not optimistic. A refusal shows the
     daemon's reason in the dialog, which stays open, and the task stays as it
     was. The new host shows through `task_updated`.
130. Stacked tasks. A task whose `stacked_on` (012) is not empty shows a badge
     "Stacked on <upstream title>" on its board card and in its panel header.
     With more than one upstream the badge shows the first title and a count
     of the others, as "Stacked on <title> +2". The card's badge holds the
     full list in its tooltip and its accessible name. The panel header's
     badge shows the same summary: the first title is a link that opens that
     task, and the count opens a list of the other titles as links. A task
     with an empty `stacked_on` shows no badge, and a `task_updated` event
     that empties it takes the badge away without a reload.
131. Shared columns. A workflow column with `session:` has no agent of its
     own. The task form and the New dialog show no model, effort or
     skills input for it, and its row says "Worked by the agent of <title>",
     with the title of the column it names. The forms send no agent for it.
     The task panel's step track and the board card's step dots show, on that
     column, the agent of the column it names, with its session link and the
     line "shares <title>". A workflow with no `session:` shows as before.
132. The worktree browser. The task panel's Diff tab and the pull request
     panel's Diff tab mount one component on a subject, a task or a pull
     request, with its host. It has a tree pane and a content pane, and it
     reads on the panel's host through `api(host)`.
     - The tree folds the flat entries of `GET …/tree` by directory, with the
       directories that hold a changed file open. A changed entry carries its
       change mark, added, modified, deleted or renamed, and a renamed one
       names the path it had. It also carries its own counts of added and
       removed lines, or says it is binary, read once for the whole change
       from `GET …/diff?stat=true`, whose quoted names are read back to the tree's
       names; a Skeleton stands in for them until they
       arrive. The toolbar counts the changed files. A filter
       narrows the tree by name, and Previous and Next step through the files
       in the order the tree draws them, wrapping at each end.
     - A toggle shows the changed files alone, which is the default, or the
       whole tree. The file on show stays on show across the toggle.
     - A changed file opens its diff alone, read with `path=`, in the diff
       editor. A deleted file opens its diff. An unchanged file opens its
       contents from `GET …/files?path=`, highlighted by its extension with
       `CodeBlock` and `languageForPath`. A binary or a truncated file says
       so and shows no text. The toolbar has Wrap and Expand, each an icon with its name, and no Raw
       toggle: the browser never reads the whole diff. Expand lifts the
       browser into a dialog with the tree beside the file, keeping the file
       picked. The dialog has the size of the expanded console, whatever the
       length of the file, so a move between files does not resize it. A
       request with no changed file shows the empty state and cannot be
       expanded.
     - A changed file of more than 3000 lines says so, and shows its diff as
       plain text behind its "Show anyway" button. Text that the parser
       cannot read as a file diff shows as plain text above the file. A
       response with such text and no hunk shows whole.
     - The diff editor draws the rows of the hunks as git wrote them, also
       among repeated lines, and compares the two sides no second time. So
       each line that a hunk holds has one row, on its side, with its number.
       The deleted lines at the end of a hunk stand above the next header.
     - A card of the app can stand between two lines of a diff, above or below
       its line. It stays in view under a sideways scroll, as wide as the part
       of the diff that shows. A card of a deleted line stands between that
       line and the one beside it, also inside a run of deleted lines, and
       each number stays beside its line. A side of one blank line is a side.
       A card that arrives late does not move the lines that the reader
       reads. The cards of a file whose diff
       does not show their line, or that has no diff, stand above the file.
       Rules 133 and 139 draw such cards.
     - The file on show stays on show when the toggle changes, and a change
       that empties keeps the expanded dialog open with its
       Collapse button. Another task or request opens in its own default view.
     - The browser opens a path at a line range on a side when a caller asks,
       marks the range and scrolls it into view: the diff editor marks the
       lines of the new or the old side, and a file's contents tint the
       lines. A new ask opens the file again, the same range of it included.
       The steps of rule 133 use this hook, with a card to scroll to.
     - With a `409` from the daemon, a task shows the daemon's own words, the
       empty state of a branch that does not exist yet. A review or babysit
       task shows the change of its request (012). A pull request shows
       "The repository holds no commit of this request", with the panel's
       Start review action beside it:
       `ui/src/features/pull-requests/pull-request-panel.test.tsx::says that the repository holds no commit of the request, with Start review beside it`.
       Any other refusal, as the range error of 029 rule 12, shows the daemon's reason with a retry:
       `ui/src/features/pull-requests/pull-request-panel.test.tsx::shows the daemon's reason for a range it cannot tell, not that no commit is held`.
       The browser reads nothing for a request Ariadne holds no row of, and
       says that the change shows after a review or babysit session starts:
       `ui/src/features/pull-requests/pull-request-panel.test.tsx::reads no change of a request Ariadne does not work on, and says why`.
       Until the tree answers, a Skeleton shows.
     - `task_branch_updated` and a `task_updated` that carries a transition
       refresh the tree, the open file's diff and the files read of a task.
     - A pull request reads its tree, stat, diff and files again when its tab
       opens, and when the `head_sha` or the base branch of its details
       changes. No event reads them again: `session_created`,
       `session_updated` and `pull_requests_changed` read the details, the
       lists and the explanation. A read that failed is read again on these
       events, so a session that starts ends the `409`. The keys are `tasks.tree`, `tasks.file`,
       `tasks.diff`, and the same under `pullRequests`, each under the
       detail key.
133. Explanations (044). The worktree browser of rule 132 explains its change.
     - The toolbar has one control for the explanation, on both subjects. A
       Skeleton stands in for it until the explanation is read.
     - With no explanation, the control reads "Explain". A click opens a
       popover with the model picker of rule 14 over the models of the panel's
       host. **Start explanation** posts `{model, effort}` to
       `POST /v1/tasks/{id}/explanations` or
       `POST /v1/pull-requests/{id}/explanations` on that host. With no model
       it is disabled. A refused start shows the daemon's sentence in the
       popover and keeps the pick, also where the explanation showed as
       running before the daemon refused it.
     - The app keeps the model and the effort of the last start that the
       daemon took, across restarts, also where the reader left the panel
       before the answer. The picker opens on them, for each
       subject. The first use has no pick.
     - While an explanation runs, the control says so and links the panel of
       the explainer's session. No notice shows, and no second start.
     - With a `done` explanation of the head on show, the control has an
       outline and no accent fill. It shows the count of the steps, then "Step 2 of 7", with
       Previous and Next. A click on it opens a popover with the model, the
       effort and the short head. The popover lists each step with its number,
       its title and the file of its first anchor, and marks the current one. A
       pick goes to that step as Next does, and closes the popover. **Explain
       with another model** opens the picker in its place.
     - The browser reads `GET …/explanation` under `tasks.explanation` or
       `pullRequests.explanation`, under the subject's detail key. A `404`
       means no explanation, and no notice shows. `explanation_updated` writes
       the event's explanation into that key with no refetch. A read under way
       is started again instead. A failed read shows its error with a retry.
     - No pane holds the steps. Each step of a `done` explanation is a card
       above the first line of each of its anchors, in the diff of that file.
       The card has an accent edge. Its title row has a lamp, the title and the
       number of the step, as "2/7". The body goes through `Markdown`. An anchor on a
       line that the diff does not show, or in a file with no diff, shows its
       card above the file, one for each step. A step with no anchor in the
       tree shows above the file on show while the control is on it.
     - Previous and Next open the file of the first anchor of the step, mark
       its lines and scroll to its card. They stop at each end.
     - Each file of the tree that holds an anchor of a step has a lamp, whose
       accessible name gives the steps, as "Explained in step 2, 3".
     - An anchor or a reference that names the old path of a renamed file opens
       the renamed file.
     - An inline `path:line` or `path:first-last` in a body opens that file at
       those lines, where the path is in the tree. Other text stays text.
     - A `failed` explanation shows its reason in a notice under the toolbar,
       with Explain again. That opens the picker of the control.
     - Where `head_sha` is not the head that the tree answers, the notice says
       that the change moved, and offers Explain again the same way. The
       control then has a dashed edge and an icon named "Outdated".
       Its steps stay to read. A `failed` explanation of another head shows
       both: its reason in the notice, and the outdated control.
     - The explanation adds no pane and no row to the browser. The toolbar is
       one row at each width of the browser. Below 32rem, the choice of the
       files and Wrap are in one menu, More diff options. Each state of the control has that height, and so
       has a change with no explanation, in the panel down to its narrowest
       width of 24rem and in the expanded view. The count of the files is cut
       short where the control needs its room. A notice row shows
       only for a failed, an outdated or an unreadable explanation.

134. The AI Gateways models table reads the default decision model from
     `local` when the screen opens (042, rule 28). Each row opens its detail
     by pointer, Enter, Space or its first menu item, **Open**. Once the
     selection loads, a decision model offers **Set as default** and reads
     **Not default** (042, rule 25). The row matching both selection fields
     reads **Default** and offers **Clear default**, even if its model type
     changes. The header of its gateway has the **Default** pill (042, rule
     23). The default actions write the pair or two nulls to `local`. The
     desktop updates the selection on `decision_model_updated` (042, rule 30).
134a. The same table, by its row menu, selects the coding models of a gateway (042, rules 25a
      and 25b).
135. A finished compaction with a summary opens it from its line. The line
    keeps its text, `Compacted the context`, and `aria-expanded` opens the
    summary under it. The line is a row that opens a block, as rule 112a
    draws it: one chevron, a hover state and a focus ring. The summary is the Markdown of its text, under a
    section named `summary`, and its other blocks show as rule 104 says. A
    compaction with no summary text and no other block keeps its plain line,
    with no button. A failed compaction shows its error as before, and no
    summary takes its place.
136. The plus menu of the console (rule 22e) changes the mode and the config
     options of a live session (021, rule 27), such as the model and the effort.
     - It lists the mode first, then each option that has values, each with its
       current value. An entry opens its values in place of the list, as radio
       items under a `Back` button, with the keyboard on the current one.
     - `Ctrl+G` opens the menu from the console, with the keyboard on the first
       of these entries. It opens nothing where there is none. The arrow keys
       and Enter pick.
     - The status rows have no button for them.
     - A line under the rows shows each pending choice, and each refused one
       with its reason, the value that stays and `Dismiss`.
     - A value shows as current when the session state holds it.
     - An ended session lists neither the mode nor an option.
137. A session that waits for a login (021 rule 26) shows a login card above
    the input of its console, while the session is live and its session state
    has a `login`. The card closes when the state has no `login`.
    - The card lists each method with its name and its description.
    - An agent method has a **Log in** button. It posts the method id to
      `POST /v1/sessions/{id}/console/login`.
    - A terminal method shows its command, with a copy control, and the host of
      the session. The desktop runs no command.
    - **Retry** posts a null method id.
    - The card shows the reason of the newest `session.login_required` event of
      the session (`GET /v1/events`). It keeps the methods after a failed login.
      It also shows why the daemon refused a request.
    - The blocked banner of the session says that the agent needs a login, not
      that it asked a question. It does so on each tab of the session.
    - The attention list shows the console item of 031 rule 11b, with a link to
      the console.
138. Application tables use the shared `DataTable` for the rounded border,
    small muted column headings, base text size, cell spacing, top alignment,
    row hover, and loading, empty and error states. Screens supply the columns
    and their content. A folding table stacks its rows below 60rem. A scrolling
    table can keep its last column pinned with opaque cells. A pinned cell
    shows the color of its row at each moment: during the hover fade, on a
    selected row and on a row with an open menu, in both themes.
    - The last column is named **Actions** for screen readers. A shared
      `RowMenu` puts all row actions behind one vertical ellipsis button with
      the accessible name “Actions for” followed by the row name.
    - The keyboard opens the menu, moves through its items, and dismisses it.
      Focus returns to the trigger after dismissing the menu or closing its
      dialog. Menu and dialog interactions stay separate from row activation.
      Items can show a disabled reason or pending state. Destructive items
      use the destructive style.
    - The Forge tabs fold without horizontal scrolling down to 33.9rem.
      Pull requests open their panel from the row or the first menu item,
      **Open**. Closing a panel opened from the menu returns focus to the
      trigger. The first menu opening loads the request's actions. The Issues
      menu offers **Create goal**, which opens the New dialog on the issue (rule 148). Rows already
      shown keep their open menu or dialog opener when another host's read
      completes.
    - The Hosts table folds (rule 52c). A Hosts menu offers Update, Reconnect, Sync
      now, View logs, Edit and Remove where applicable. Saved setups and
      updates offer their Continue action and, for a stopped setup, Discard
      setup. When the first read
      of the hosts fails, the Hosts table says "Could not load the hosts" with
      the reason and a Retry, and keeps the row of `local` and the saved
      setups. Rows that mount do not read the hosts again after that failure.
      When a later read fails, it shows the refresh warning of rule 20.
    - The Repositories table folds in the same way (rule 67a). Its menus offer
      Edit and Remove.
    - The models table of a gateway folds in the same way (042, rule 25c). It
      is in the section of the gateway (042, rule 23), which draws the border.
    - Learned permissions and agent models scroll sideways
      with their menus pinned. Learned
      permission menus offer Open and Remove. A pointer click, Enter or Space
      on a learned permission row still opens its detail. The model checkboxes
      and bulk controls keep their places (rule 30d–30e).
    - The Sessions screen and the sessions table of a panel scroll sideways
      with their menus pinned. A session menu offers **Open**, the copy and
      console entries of the session, Switch, then Resume or Kill. Switch,
      Resume and Kill show under the conditions of the session panel, and act
      on the host of the session. Switch waits for the goal status, which the
      first menu opening loads. Kill asks for confirmation. Its dialog stays
      open with its progress or its error when a filter hides the row. The
      session id is plain text, whole in its title. A click, Enter or Space on
      a row opens the session. Closing a panel opened from the menu returns
      focus to the trigger.

139. Review comments. The worktree browser of rule 132 shows the forge comments
    of its change, the same for a task and for a pull request.
    - A request shows the comments of `GET /v1/pull-requests/{id}/comments`. A
      task shows those of the request it opened, which
      `GET /v1/pull-requests?task=` names. A task with no request shows none.
    - The key is `pullRequests.comments`, which is not under the detail key:
      each read asks the forge, and each move of a session refreshes the
      detail. `pull_requests_changed` reads the comments again.
    - Each thread is a card below its line. Each comment has its author, its
      time and its body through `Markdown`, the oldest first. The line is of
      the `side` of the comment (026 rule 10). With no side, it is of the new
      one, and of the old one in a deleted file.
    - A resolved thread shows collapsed, and opens on a click.
    - A thread with a path and no shown line stands above its file. An
      `outdated` thread stands there too, and names the line it was written
      on. A comment with no path, or on a path that the tree does not have,
      does not show.
    - A comment has no reply action and no resolve action.
    - A Skeleton shows in the toolbar until the comments are read. A failed
      read shows its error with a retry.

140. The app has no more than 2 slow reads of one host in flight at a time.
    The webview opens at most 6 connections to a host, and each stream holds
    one, so a fast read always finds a free one. A slow read reaches `git` or
    the forge, or reads a full list. `ui/src/api/slow-reads.ts` alone names
    them, by route:
    - lists: `/v1/goals`, and each page of `/v1/sessions` and `/v1/tasks`;
    - `git`: `diff`, `files` and `tree` of a task and of a pull request, and
      `/v1/sessions/{id}/console/files`;
    - forge: `/v1/pull-requests/{id}/comments`,
      `/v1/repositories/{id}/issues` and
      `/v1/repositories/{id}/pull-requests/{number}`.

    Only a `GET` counts. The other slow reads wait, and start in the order
    they were asked. A read holds its place until its whole body arrives, it
    fails or it is cancelled. Each query passes its abort signal to its slow
    read, so a cancelled read that waits leaves the queue and is never sent.
    A fast read never waits. The duration of rule 6 includes the wait.
141. The rows and the columns of the goals board. The list is a dense table
     with no line of its own for the "Tasks" heading, which is in the screen
     header. One line names its columns: Task, Workflow,
     Tokens, Cost, Updated and PR. A Host column stands after Task while a row
     names its host (rules 57a and 74), and a Goal column directly after Task
     where rule 143 says so. The line stays at the
     top while the rows scroll.
     - A task row is one line, 28 CSS pixels high. It has no border and no
       fill, and pointer hover and keyboard focus give it a soft tint.
     - Task: the state icon of rule 39 starts the row. The title follows it,
       then the session attention badge, which is its dot where the cell has
       little room, then the dependency mark of rule 144.
     - Workflow: a mini pipeline, with one mark for each step of the workflow
       and a line between each two marks, then the name of the current step. A
       review or babysit row names its operation there instead (rule 145). A
       done step is a check, the current step a filled mark, and a later step
       a ring. No mark folds away. Rule 142 says up to how many steps each
       mark keeps this form and its tooltip. The tooltip of a mark gives the step, its
       description, and the model, effort, skills and session link of its
       agent, or says "none staffed" (rule 39). A task with no workflow shows
       the model of its one agent (012) in place of the marks. The row of a
       daemon older than that field names no model until the whole task is
       read, which the pointer or the focus on the row starts.
     - Tokens: the `↑input share ↓output` figure of the task's `usage`, as on
       each other screen, without its cost. Its tooltip gives the input, the
       cached share, the output, the cost, and one line for each step: what its
       agent spent, "shares <title>" for a shared column, or "not started".
     - Cost: the cost of rule 31a, at the right of its column. A dash stands
       for an empty cost.
     - Updated: the last activity of rule 39, as a short age such as "12m".
     - PR: `#number` as a link that opens the request.
     - The goal line has the same figure and cost, from the daemon's own total
       of the goal, in the Tokens and Cost columns. The app adds up no usage of tasks, goals
       or sessions, and so shows no total of the whole board.
     - A row is one link to `?task=` with one tab stop. The goal link, the PR
       link, the menu button of rule 129 and the mark of rule 145 are outside
       that link and take no tab stop.
142. The widths of the goals board. The board is one grid, and each line takes
     its columns, so the columns align from line to line. From 33.9rem wide up,
     the board never scrolls sideways. Below 33.9rem it scrolls sideways and
     cuts no column more. It is a CSS container, so its own width decides the
     columns, and a pinned inspector narrows it like a narrow window.
     - Below 60rem the name of the current step hides, but not the operation
       name of rule 145. Below 54rem the Goal
       column hides, below 50rem Host, below 46rem Updated, and below 40rem PR. A hidden column
       hides whole, with its name, and takes no width.
     - The title, the state icon, the pipeline marks, the tokens and the cost
       show at each board width, and so does the menu button. The marks, the
       figures and the names of the shown columns are never cut. The title
       gives up its width first, and ends in an ellipsis. Its column keeps
       11rem, or 13.5rem with the `Tree` of rule 144 on. Below 44rem the output of
       a token figure stands under its input, in the same 28px line.
     - The marks of a workflow keep their full size where they fit. The marks
       of a long one are smaller, and stand on two or more lines in the row's
       28px. These run from left to right and back in turn, so a line still
       joins each two steps that follow each other. The marks of one workflow
       have one size.
     - The form and the tooltip of each mark (rule 141) hold for a workflow of
       up to 200 steps. Up to there, no mark touches another, and each is whole in its cell,
       at least 3px wide, and takes the pointer. The daemon sets no limit of
       steps. A longer workflow still has one mark for each step, but its marks
       can be too small for their form and their tooltips, by decision: 28px
       of height has no room for more. The task panel shows its steps in full.
     - The narrowest board the app draws is 33.9rem: the window is at least
       900px wide, and a pinned inspector needs a 72rem window and leaves
       48rem beside it.
143. The `Group` control stands in the goals screen header. It has no label
     beside it: its choices say `Group by goal`, `Group by status` and
     `No group`. This spec calls these forms `Goal`, `State` and `None`. It
     starts on `Goal`. Each form shows the same tasks: those that the status
     filter, the title search and the host selection leave, the tasks of folded goals and sections
     included in the count.
     - `Goal` is the list of rule 39: the goal lines, the folds and the order
       of the groups.
     - `None` is one flat list with no goal line. It sorts the tasks in three
       bands: the tasks that need the user, then the live tasks, then the
       finished and cancelled ones. In a band, the task with the newest
       activity (the Updated cell of rule 141) is first.
     - `State` has four sections, in this order: `Needs you`, `Working`,
       `Waiting` and `Done`. `Needs you` holds each task with a session
       attention flag, each failed task and each stalled task, and these are
       the tasks that need the user under `None` too. `Working` holds the
       other tasks in progress, `Waiting` the pending and ready ones, and
       `Done` the finished and cancelled ones. The task with the newest
       activity is first in its section.
     - Under `State` and `None`, rule 145 moves a review or babysit row from
       this order to directly under its original task.
     - A section line has a fold chevron, the name and the number of its
       tasks, "N loaded" while a host has more pages (rule 57b). A section
       with no task does not show. `Done` starts folded.
     - Under `State` and `None`, the Goal column shows the title of the task's
       goal as a link to `?goal=`. It is empty for a task with no goal. No
       goal line shows, so an attention item of a goal alone has no block
       there; the attention strip still lists it (rule 59).
     - The attention blocks of a task show below its row in each form, but
       not in a folded goal or section.
     - With no task to show, `State` and `None` have one muted line that says
       so.
     - The form and each fold are kept in `localStorage`, across a restart.
144. The `Tree` toggle stands after `Group` in the goals screen header. It is
     one button with its text inside, filled while on. It is off at first, and
     is kept in `localStorage`, across a restart.
     - With the toggle on, a task stands under a task that it depends on,
       where the two are in the same group of rule 143: one goal, one section,
       or the whole flat list. The other tasks keep the order of their group.
     - A task with more than one dependency in its group stands under the
       lowest of them in the drawn list, so it is below each of them.
     - Lines join the two rows: from under the state icon of the upper row to
       the state icon of the lower one, past the attention blocks between
       them. The lower row is indented by one level, 1rem. The indent grows
       for four levels at most, and a deeper task stands at the fourth. Rule
       145 has the one exception. There
       the two icons are in one column, so a straight line joins a task to its
       dependency when that is the row directly above. When other rows stand
       between them, no line is drawn, and the task's mark counts that
       dependency too.
     - A task has a dependency mark: a link icon and the number of its
       dependencies that the tree does not draw as its parent. With the toggle
       off, that is each dependency. A task with none left has no mark. The
       mark also counts a dependency that is hidden, folded or not loaded.
     - The tooltip of the mark names each counted task by its title. The title
       of a task that is not loaded is read when the tooltip opens. The row's
       hidden description gives the parent and the counted tasks too. The mark
       takes no tab stop.

145. A review or babysit row of the goals board stands under its original
     task. Such a row is a task with an `operation` (012). Its original task is
     the shown task with the same `pr_url` and no `operation`.
     - The app pairs the two through `pr_url` only. An id is unique on one host.
     - Where two shown tasks have that `pr_url`, the row takes its own host's
       task. Else it takes the first one.
     - Under `Goal` and `None` (rule 143), the row shows directly under its
       original task, in the group of that task. It folds with that group.
     - Under `State`, it does so where the two are in the same section. Else it
       stays in its own section, at the place of its activity.
     - A row apart from its original task has a mark at the end of the Task
       cell. The mark is a link to the panel of that task. Its tooltip and its
       accessible name name the task. It takes no tab stop.
     - A review and a babysit of one request both show, the review first.
     - With `Tree` (rule 144) on or off, a tree line joins the row to its
       original task. The row is indented one level, also past the fourth level
       of rule 144.
     - With `Tree` on, these rows show before the tasks that depend on the
       original task.
     - A row with no shown original task keeps the place of rule 143. A row
       whose original task the status filter hides is one of these.
     - The progress count of a goal does not count these rows under its tasks.
     - A row under a task of a goal can need the user (rule 39). The goal then
       sorts as a goal that needs the user. The same applies to the group of a
       task with no goal.
     - The hidden description of the row gives "Original task <title>".
     - The Workflow cell names the operation, `Review` or `Babysit`, at each
       board width and in each task status. Rules 141 and 142 show a step name
       instead, only for a current step on a wide board.
     - Each row shows one time in the list: under its original task, or at its
       own place, and never at both.

146. The New dialog starts a session, a task or a goal. One dialog serves the
     three, and the shell mounts it over any screen.
     - A switch at its top has Session, Task and Goal. While the dialog is on
       top, ⌘1, ⌘2 and ⌘3 (Ctrl elsewhere) pick them, from a field too.
       ⌘Enter creates.
     - `N` opens it on the kind of the last create, and on Goal before the
       first one. An entry that names a kind opens it on that kind (rule 85).
     - The dialog has no title field. It opens with the focus in the
       description, and the daemon names the work (012).
     - One compact row under the description holds the settings. Session has
       repository, model with effort, and host. Goal has repositories,
       workflow, model with effort, and host. Task has repository, workflow and
       host, with its agent rows under them (rule 86).
     - A required setting with no value is named under the form, and stops the
       create. A create that the daemon refuses keeps the dialog open with all
       its values and the reason.
     - No setting is cut off at the narrowest window of the app, 900 by 600
       pixels. The effort of a model shows whole where its name does not.
147. After a create, a task opens its panel over the screen. A session opens its
     console, and a goal the console of its orchestrator, on the host of each.
     - A starting state stands until the agent runs. It says why where the
       daemon has recorded a reason or the host is held. The user can leave it,
       and then nothing opens by itself, or open the task or goal at once.
     - The task or goal opens with its reason, in a warning that stays, when the
       task fails or is cancelled, or when the daemon gives up on the
       orchestrator. An orchestrator that the daemon starts again is waited for.
     - The wait ends after one minute. A session that is still starting then
       opens its console. Else the task or goal opens with its reason.
148. The New dialog opens on the choices of the last create of its kind.
     - Session, Task and Goal each keep their own repositories, workflow, host,
       and models with their efforts. Task keeps its agent rows for each
       workflow. `ariadne.settings` holds them, so they survive a restart. The
       app saves them only after a create succeeds.
     - Each value is the user's own edit, else the saved choice, else the
       default. A saved choice counts only while the lists of its host have it
       and it is turned on. Else the setting is empty or on its default, and the
       saved choice never reaches a create. After the user changes the host of a
       goal, the saved repositories on screen count as picks, and the saved
       workflow does not fill the field (rule 79).
     - The dialog opens on the picked host. Under All it opens on
       the saved host, else on `local`. An unreachable host gives way to
       `local`. A saved model of another host is not used.
     - From an issue, the dialog takes the description, repository and host of
       the issue, and sends its title and URL. It takes only the model and its
       effort from the saved choices, where the host has them.
     - A change of kind keeps the description and each edit that the new kind
       also uses. The saved choices of the new kind fill the other settings.
       Skills are a setting of Task alone: a session never takes them.
     - A filled setting is no edit. A dialog with no edit closes with no
       question.

149. Each header has one layout and one action model.
     - One component, `HeaderActions` (`ui/src/components/header-actions.tsx`),
       draws the actions of the goal, task, session and pull request panels,
       of a gateway section, of the AI card and of the flags row of an agent.
       In a panel of the pane, each action is in one overflow menu, and none is
       an icon button. The other headers show at most two primary actions as icon
       buttons, then one overflow menu. Cancel, Delete, Kill, Stop, Remove, Uninstall and each other
       destructive action are in the menu.
     - A pane has no row for its frame controls. The title row ends with the
       menu, then Pin, Expand and Close, and has no other icon. A window too
       narrow to pin has no Pin, and a panel with no action has no menu. This holds for each panel and for
       each session drill-down. Close is last in view and in tab order. The
       breadcrumb names the ancestor alone. A header that replaces the header
       of a loading panel keeps the focus on the same frame control.
     - The tabs of a panel stay in view while the panel body scrolls.
     - One component, `OverlayHeader`
       (`ui/src/components/ui/overlay-header.tsx`), draws the header of each
       sheet and each dialog. Close is at the top right, and no other control
       is under it, in the daemon logs drawer too. A sheet or a dialog opens
       on its first control after Close, and on Close where it has no other.
     - The titles of a screen, a pane, a sheet and a dialog have one style
       (`HEADER_TITLE`). The titles of the sections in them have one style
       (`SectionTitle`).
     - The icon buttons of one header have one size, a tooltip and an
       accessible name, also the clear button of a scope chip: 2rem in the
       screen header, 1.75rem in the other
       headers. The small copy control beside an id or a path is a part of
       that value and keeps the size of its text.
     - The console bar is one row of icon buttons of one size. The title and
       the status are cut before a control.
     - The tabs of Forge and Permissions follow the title in the screen
       header. No row of the body holds only tabs. Below 72rem of header, a
       tab shows its icon alone. The tabs of a screen header are as high as
       its buttons at each width.
     - The Skills and Workflows editors do not repeat the name that the picker
       shows. Save and Discard are in the screen header, only while the
       document has changes. When they leave, the focus goes back to the text.
       Reset or Delete is in the overflow menu beside them.
     - The Dashboards screen keeps its picker and New dashboard inline. Reset,
       Rename and Delete are in one overflow menu.
     - A dialog that an action opens returns the focus to the icon button, or
       to the menu trigger, that opened it.
150. The columns of the Pull requests table. The header has one row:
    Request, CI, Approval, Ariadne work and Updated. The actions column has no
    visible heading. No heading groups other headings. A row has one cell
    under each heading (026 says what each value means).
    - Each value is a pill: a tint, an icon and its word. Its tooltip and its
      accessible name give the fact and the value.
    - CI shows the pill of its value: Passing, Failing, Running, No checks or
      Unknown.
    - Approval has two rows. The first shows “Forge” and the pill of the
      forge approval. The second shows “Ariadne” and the pill of the Ariadne
      review.
    - Ariadne work has two rows, level with the rows of Approval. The first
      holds the Task link or the Babysit link, and the second the Review link.
      Each link is a pill in the colour of its host (rule 82), with its icon,
      its word and, under rule 74, its host's icon. The host's icon has the
      colour of the word. A link is muted until the hosts answer. A row has
      one link for each host,
      and wraps where the links do not fit. A row with no session is empty and
      keeps its height, so a Review link stands beside the Ariadne review.
    - The words and the pills align in each cell and down each column. No
      content leaves its cell.
    - Below 60rem of table, CI, Approval and Ariadne work follow side by side
      under the title, and wrap onto more lines where they do not fit, as with
      sessions on many hosts. Approval keeps its two rows. An empty row of
      Ariadne work takes no height. “CI” stands before the CI pill. The menu
      stands at the end of the last line.
    - A click on the space around a link opens the panel of the request.
151. Each facts block has one design, `FactList`
    (`components/fact-list.tsx`). The blocks are in the goal, task, session and
    pull request panels, the learned permission sheet and the AI gateway model
    sheet. The AI card of a named host takes the same design.
    - The label is above the value, in `text-xs`, with no card frame. No
      caller selects a size, a gap, a frame or a column count.
    - The column count follows the width of the block, not of the window: one
      column below 20rem, two from 20rem, three from 32rem and four from 48rem.
    - An identifier, a path, a branch and a commit id are mono text with a
      copy button. A commit shows its first ten characters and copies whole.
    - A branch, a commit and a pull request show their icon in each place.
    - A link has one style: an underline on hover.
    - One long value (a path, a branch, a key, a text over 40 characters) or
      a list takes the full width. The limit holds for each free text, such as
      a title, a model pin with its effort or an owner. A title wraps and is
      not cut.
    - A fact with no value does not show. No block shows a dash or placeholder
      words. A count of zero is a value and shows.
    - A facts block always shows.
    The facts of each place, in order:

    | Place | Facts |
    | --- | --- |
    | Goal panel | `Orchestrator`, `Tokens`, `Issue`, `Repositories` |
    | Task panel | `Branch`, `Worktree`, `Tokens`, `Merge commit`, `Pull request` |
    | Session panel | `Goal`, `Task`, `Pull request`, `Step`, `Model`, `Continues`, `Directory`, `Agent session id`, `Tokens`, `Needs attention since` |
    | Pull request panel | `Request`, `Repository`, `Author`, `Branches`, `Head`, `Unanswered comments`, `Base`, `Kept by`, `Failed checks` |
    | Learned permission sheet | `ID`, `Repository`, `Level`, `Family`, `Key`, `Risk tags`, `Scope`, `Target`, `Selected option`, `Learned`, `Updated` |
    | Learned permission sheet, AI list | `AI label`, `Danger`, `Allow probability`, `Deny probability`, `Allow threshold`, `Deny threshold`, `Cap`, `Risk tags` |
    | AI gateway model sheet | `Model ID`, `Gateway`, `Type`, `Decision model`, `Coding model`, `Context window`, `Owner`, `Created`, then the section `Other fields` (042 rule 26) |

    The `Issue` link shows `#<number>`, or `Issue` where the URL has no
    number. `Repositories` shows the folder of each repository and its base
    branch. A session inside a goal's or a task's panel leaves out the facts
    that point back at it.

## Acceptance criteria

- A facts block has one design, and its columns follow its own width
  (rule 151;
  `ui/src/components/fact-list.browser.test.tsx::draws $count columns in a box of $width px in a window of $viewport px`,
  `::draws the facts of a pane of %s px in %s columns, with no fact cut or past the pane`).
- A free text takes the full width when it has more than 40 characters, and one
  column when it does not (rule 151;
  `ui/src/components/fact-list.browser.test.tsx::gives a text of over 40 characters the full width, and a text of 40 one column`,
  `ui/src/features/sessions/session-detail-view.test.tsx::gives a %s title and model pin the width of its length`,
  `ui/src/features/goals/goal-panel.test.tsx::shows the orchestrator pin %s on the full width: %s`).
- Each place shows its own facts by the value rules, and no fact with no value
  (rule 151;
  `ui/src/features/goals/goal-panel.test.tsx::lists the facts of the goal, with a short issue link and each repository on the full width`,
  `::shows no goal fact that has no value`,
  `ui/src/features/tasks/task-panel.test.tsx::lists the facts of the task, each branch, commit and pull request with its icon`,
  `::shows no task fact that has no value`,
  `ui/src/features/sessions/session-detail-view.test.tsx::lists every fact of a session that has them, in one order`,
  `::shows no fact that has no value`,
  `ui/src/features/pull-requests/pull-request-panel.test.tsx::reads its facts by name, renders its description, links the forge, and removes nothing`,
  `::shows each branch and the head commit with its icon, in mono text with a copy button`,
  `ui/src/features/permissions/learned-tab.test.tsx::shows every field, with the tool call, the options and a null output as JSON`,
  `::shows no fact that has no value`,
  `::shows the output's label, both probabilities, danger, both thresholds, the cap and the tags where the model was called`,
  `ui/src/features/ai-gateways/ai-gateways-page.test.tsx::shows the details of a model in a side panel`,
  `::opens the panel from any cell of a model, and leaves out what the gateway does not say`).

- Rule 129, the task panel header:
  `ui/src/features/tasks/task-panel.test.tsx::copies the task id from one button of the panel heading, with no menu`,
  `::runs %s from the task menu, with no icon of its own`.
- Rule 149, the actions:
  `ui/src/components/header-actions.test.tsx::draws at most two primary actions as icons, then one overflow menu`,
  `::keeps a destructive action in the menu, also when it is marked primary`,
  `::draws the actions of each surface`,
  `::returns the focus to the control that opened a dialog`,
  `ui/src/features/pull-requests/pull-request-panel.test.tsx::puts each action in the menu, and none as an icon, when %s`,
  `ui/src/features/agents/agent-install.test.tsx::asks before an uninstall`,
  `ui/src/features/ai-gateways/ai-gateways-page.test.tsx::gives the focus back to the control that opened each dialog`.
- Rule 149, the panes:
  `ui/src/components/pane-header.browser.test.tsx::draws the menu, Pin, Expand and Close, and no other icon, on the title row of the $name panel at $width px`,
  `::keeps the tabs of the $name panel in view as its body scrolls`,
  `ui/src/components/panel-sheet.test.tsx::ends the header with the actions, the id, Pin, Expand and Close, in tab order`,
  `::names the ancestor alone in the breadcrumb`,
  `::keeps the focus on Close when the loaded header replaces the loading one`.
- Rule 149, the sheets and the dialogs:
  `ui/src/components/ui/overlay-header.test.tsx::is the one header of each sheet and each dialog`,
  `::is the only place that draws the title of an overlay`,
  `::opens a %s on its first control after Close`,
  `ui/src/components/ui/overlay-header.browser.test.tsx::puts Close at the top right of $name, over no other control, at $width px`.
- Rule 149, the titles:
  `ui/src/components/screen-header.browser.test.tsx::gives the pane, a dialog and the logs drawer the style of the screen title`,
  `ui/src/components/section-title.test.ts::draws every section title of a screen, a pane and a dialog with SectionTitle`.
- Rule 149, the screen header:
  `ui/src/components/screen-header.browser.test.tsx::keeps the $name header one row high with its whole title and every control, at $widths px`,
  `::gives each icon button of the $name header one size and a name`,
  `::shows a tooltip on $names`,
  `::gives the clear button of the %s scope the size of the Sessions header and a tooltip`,
  `::keeps the tabs of Forge and Permissions out of the body`,
  `::gives the tabs of the $name header the height of its buttons`.
- Rule 149, the console bar:
  `ui/src/features/sessions/trajectory/console-layout.browser.test.tsx::draws the console bar as one row of equal icon buttons with tooltips, at every width`.
- Rule 149, the editors:
  `ui/src/features/skills/skill-editor.test.tsx::shows Save and Discard only while the document has changes`,
  `::gives the keyboard back to the text once Discard leaves the header`,
  `::returns the focus to the menu trigger when the reset dialog closes`,
  `::does not repeat the name the picker shows`,
  `ui/src/features/workflows/workflow-editor.test.tsx::shows Save and Discard in the screen header only while the document has changes`,
  `::does not repeat the name the picker shows`,
  `::offers Reset for a shipped workflow and Delete for a user workflow`.
- Rule 149, Dashboards:
  `ui/src/routes/dashboards.test.tsx::keeps the picker and New dashboard inline, and the other actions in one menu`,
  `::returns the focus to the menu trigger when a dialog of the menu closes`.
- Rule 133, the narrow toolbar:
  `ui/src/features/tasks/worktree-browser-toolbar.browser.test.tsx::chooses the files and the wrap from the menu of a narrow toolbar`.
- Rule 146: `ui/src/features/new/new-dialog.test.tsx::has a switch of the three kinds, no title field, and the focus in the description`,
  `::shows the settings of each kind in its row`,
  `::names each required setting with no value, and creates nothing`,
  `::picks the kind with Cmd or Ctrl and a digit, from the description and from a picker`,
  `::leaves the kind alone while it asks about a draft`,
  `::creates with Cmd+Enter`,
  `::says a list that did not load, and reads it again`,
  `::keeps a refused %s open with all its values`,
  `ui/src/components/app-shell.test.tsx::opens the New dialog on N, on Goal at first and then on the kind of the last create`,
  and, in Chromium and WebKit, `ui/src/features/new/new-dialog.browser.test.tsx::shows every setting of a %s whole at the narrowest window`,
  `::shows the effort of a long model whole, and reaches the last agent row by scrolling`,
  `::opens with the keyboard in the description, and changes kind with its chord`.
- Rule 147: `ui/src/features/new/starting.test.tsx::opens the panel of a created task over the screen`,
  `::shows a starting state until the agent of a session is up, then opens its console`,
  `::opens the console of a goal's orchestrator on the goal's host`,
  `::shows the task with its reason when the start of a session fails`,
  `::waits through an orchestrator the daemon starts again, and shows the goal once it gives up`,
  `::waits for the recorded reason of an orchestrator that is flagged before its item is read`,
  `::ends the wait after one minute with %s, and shows the goal with its reason`,
  `::opens nothing by itself once the user leaves the wait`,
  `::opens the task at once where the user asks for it`.
- Rule 148: `ui/src/features/new/last-choices.test.tsx::opens on Goal at first, then on the kind of the last create, with its choices`,
  `::keeps the choices in the app's settings across a restart`,
  `::saves nothing of a create the daemon refuses`,
  `::remembers the agent rows of a task for each workflow`,
  `::drops %s, and does not create with it`,
  `::drops a saved model that is turned off, and an effort its model no longer has`,
  `::puts a saved workflow that is gone back on its default, and a saved skill that is gone on the column's`,
  `::opens on the saved host under All, and on the host pick where there is one`,
  `::fills a goal from an issue, with the saved model alone, and sends its title and URL`,
  `::leaves the model of an issue's goal empty where its host does not have the saved one`,
  `::keeps the description and the changed settings through a change of kind, and fills the others`,
  `::keeps the skills of a task's agent out of a session, and shows them again on Task`,
  `::keeps a changed model on its own host through a change of kind`,
  `::does not take No workflow of a task for a goal's own choice`,
  `::closes an untouched dialog with no question, and asks about a changed setting`.

- Rule 145, in `ui/src/features/goals/goal-board-pairs.test.tsx`:
  `shows the review, then the babysit, directly under their original task in its goal, with Tree %s`,
  `shows them directly under their original task in the flat list, with Tree %s`,
  `shows them under their original task where the two are in one section of State, with Tree %s`,
  `leaves a row in its own section of State, with a mark that links to its original task, with Tree %s`,
  `keeps the place of a row that has no shown original task`,
  `keeps the place of a row whose original task the board hides`,
  `does not count a review or babysit row in the progress of its original task's goal`,
  `names the operation in the Workflow cell of a %s review or babysit`,
  `sorts a goal first when a review under one of its tasks needs the user`,
  `shows each task in one row under %s, with Tree %s` and
  `puts the row that it builds from a task event under its original task`;
  the pairs, in `ui/src/features/goals/pairs.test.ts`:
  `takes the original task that the row's own host lists, else the first of the request` and
  `pairs no row without a pull request`;
  the order and the levels, in `ui/src/features/goals/task-tree.test.ts`:
  `puts a review and a babysit under their original task, the review first, before its dependents` and
  `indents a review one level under an original task at the deepest level, and joins past it`;
  the indent, the lines, the mark and the cell in a browser, in
  `ui/src/features/goals/goal-board.browser.test.tsx`:
  `indents a review and a babysit one level under their original task, with lines, with Tree %s under %s at %srem, past the blocks of %s`,
  `keeps the mark of an original task in the Task column, over a link of its own, at %srem` and
  `indents a review one level past the fourth, under an original task that stands there`.

- Rule 144, in `ui/src/features/goals/goal-board-tree.test.tsx`:
  `draws no tree until the toggle is on, and counts every dependency of a task`,
  `puts a task under the lowest of its dependencies, and counts only the others`,
  `names each counted task in the tooltip of the mark`,
  `reads the title of a dependency that is not loaded when the tooltip opens`,
  `counts a dependency that the board hides, and draws no line to it`,
  `joins only tasks of the same group`,
  `counts the dependency of a task that no line can join to it at the deepest level` and
  `keeps the toggle on after a restart`;
  the order, in `ui/src/features/goals/task-tree.test.ts`:
  `puts a task under its dependency, and keeps the order of the list among the rest`,
  `puts a task with two dependencies under the lower one of the list`,
  `takes the lowest of the drawn list, so a task is below each of its dependencies`,
  `leaves a dependency of a different group out`,
  `indents four levels at most`,
  `joins a task past the fourth level to the row directly above it, and to no other`,
  `draws each task once in a list with a cycle` and
  `carries the line of a level past the rows that stand between two of its tasks`;
  the lines in a browser, in
  `ui/src/features/goals/goal-board.browser.test.tsx`:
  `joins a task to the one it stands under with lines, past the blocks of %s` and
  `indents four levels at most, and keeps each row whole on the narrowest board`.

- Rule 143, in `ui/src/features/goals/goal-board-group.test.tsx`:
  `groups by goal at first, and says each form in full with no label beside it`,
  `shows the same tasks as one flat list under None, in three bands, each by newest activity`,
  `sorts by the activity of a task's session where that is newer than the task`,
  `shows four sections under State, each with its name, its count and its tasks by newest activity`,
  `shows no section that has no task`,
  `links each task to its goal in a Goal column under State and None, outside the row's link`,
  `gives the same tasks in each form of Group under %s`,
  `gives the same tasks in each form of Group under a picked host`,
  `shows the attention blocks of a task below its row in each form of Group`,
  `keeps the form of Group and the fold of a section after a restart`,
  `keeps the fold of a goal after a restart`,
  `says what is loaded and loads the next page under %s` (rule 57b),
  `calls no partial page empty under %s` (rule 57b),
  `says that tasks are not loaded, and not that there are none, while a host is unread under %s` (rule 58),
  `says that tasks are not loaded while their first read is pending, under %s` (rule 58),
  `says on the line of a folded goal that its tasks are not loaded, with no count` (rule 58),
  `shows a far task with no goal once, and not its worker's copy, under %s` (rule 84),
  `names no host on a far task under a picked host, under %s` (rule 74) and
  `says that there is no task under State and None on a board of goals alone`;
  the column in a browser:
  `ui/src/features/goals/goal-board.browser.test.tsx::shows the goal of each row in its column, with %s and %srem: %s`.

- Rule 141, in `ui/src/features/goals/goal-board.test.tsx`:
  `names its columns in one line over the rows, and the host only where a row names one`,
  `makes a row one link to the task panel with one tab stop, its pull request and its menu outside the link`,
  `draws a row with no border and no fill, and tints it under the pointer and the focus`,
  `draws the workflow as one mark for each step, joined by lines, then the name of the current step`,
  `gives a mark for each step of a workflow of nine, with none folded`,
  `says in the tooltip of a mark what the step is and who works it, with a link to the session`,
  `names the model of a task with no workflow in the Workflow cell`,
  `names the model from the whole task, once read, where the row of an older daemon has none`,
  `shows the input, the cached share and the output of a task, the cost in its own column, and a dash for no cost`,
  `gives the halves, the cached share, the cost and one line for each step in the tooltip of the tokens`,
  `shows the last activity as a short age, and the request as a link that opens it` and
  `shows the daemon's own tokens and cost of a goal on its line, and adds up none`.
- Rules 141 and 142 in a browser, in
  `ui/src/features/goals/goal-board.browser.test.tsx`:
  `keeps a row on one line of 28 px, with nothing cut or scrolled, at %srem`,
  `keeps the title, every mark and the figures of a workflow of %s steps at %srem under %s`,
  `shows the name of the current step from 60rem wide up: %srem, %s`,
  `keeps the longest spelling of a cost whole on the narrowest board`,
  `puts the output of a token figure under its input below 44rem: %srem, %s`,
  `scrolls sideways below 33.9rem, and cuts no column more`,
  `starts a row with its state icon, then the title and the attention badge, and ends the figures at the right of their columns`,
  `joins the marks of a pipeline with a line, and keeps all nine of a long workflow` and
  `keeps the names of the columns at the top of the board while the rows scroll under them`.

- Rule 140: `ui/src/api/slow-reads.test.ts::has two of six in flight, sends a fast read at once, and the others in order`,
  `::counts each host alone`, `::keeps a read in flight until its body has arrived`,
  `::frees the place of a read when %s`, `::drops a read that is cancelled while it waits`,
  `::never runs a read that is cancelled before it starts`,
  `::leaves no listener on the signal of a read that ended`,
  `::frees the place of a read that is cancelled in flight`,
  `::never sends %s whose query is cancelled while it waits` and
  `::never sends the review comments that close while they wait`.
- Rule 139, the threads:
  `ui/src/features/tasks/review-threads.test.tsx::shows a thread of $of below its line, with each comment in order`,
  `::shows none for a task with no request, and asks the forge nothing`,
  `::shows a resolved thread collapsed, and opens it on a click`,
  `::lists a comment with no shown line above its file, and none that is on no file`,
  `::shows a thread of a deleted file below its line`,
  `::shows a thread of line 11 of the $side side below that line`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::puts a step and a thread at the deleted line of the hunk among repeated lines`,
  `ui/src/features/tasks/review-threads.test.tsx::lists an outdated thread above its file, though the diff shows a line of its number`,
  `::keeps a resolved thread open when a newer comment arrives`.
- Rule 139, the read:
  `ui/src/features/tasks/review-threads.test.tsx::says why the comments could not be read, and reads them again`,
  `ui/src/events/dispatch.test.ts::reads the forge comments again on pull_requests_changed, and not for each move of a session`.
- Rule 138:
  `ui/src/features/hosts/hosts-page.test.tsx::says the hosts did not load after a failed first read, and keeps local and the saved setups usable`,
  `::keeps the hosts it read under a warning when a refresh fails`,
  `ui/src/components/data-table-pinned-color.browser.test.tsx::follows the color of the %s row through hover and back`,
  `::draws no hover color on a loading or empty row (%s)`,
  `ui/src/features/sessions/sessions-list.test.tsx::opens from the keyboard or the first menu item and copies the ID without opening`,
  `ui/src/features/sessions/session-actions.test.tsx::switches from a session's row menu and follows the successor`,
  `ui/src/features/sessions/hosts.test.tsx::keeps the rows of one host when another host fails to answer`,
  `::keeps the confirmed Kill and its error visible when the live row disappears`,
  `::resumes an ended session on the host of the panel list and offers no Switch for a cancelled goal`,
  `ui/src/features/sessions/sessions-tables.browser.test.tsx::pins the row menu of %s while it scrolls sideways`,
  `::returns focus to the row menu from a session panel opened by %s with the %s`,
  `ui/src/features/models/model-table.test.tsx::shows Rank and Available as values and marks the current rank in the submenu`,
  `ui/src/features/permissions/learned-tab.test.tsx::opens a learned permission from the first item of its row menu`,
  `ui/src/features/repositories/repositories-page.test.tsx::opens the edit dialog on the repository of the row it was clicked in`,
  `ui/src/features/repositories/repositories-table.browser.test.tsx::folds each repository row at the narrowest window, in the light theme, with a word before each pill and nothing scrolled or cut`,
  `ui/src/features/ai-gateways/ai-gateways-page.browser.test.tsx::folds each model row at %s pixels in the %s theme, with a word before each pill and nothing scrolled or cut`,
  `ui/src/features/forge/forge-tables.browser.test.tsx::draws both tables in one type scale, one inset and one title style`,
  `::folds each request row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`,
  `::folds each issue row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`,
  `::loads request actions on first open and returns keyboard focus after the menu or its dialog`,
  `::returns focus to the issue actions after dismissing Create goal`,
  `::lets global shortcuts reach the window from a closed row menu`,
  `::returns focus from a request panel opened through the row menu by %s`,
  `::keeps the issue action opener when another host $result with the $surface open`,
  `ui/src/components/data-table.browser.test.tsx::pins the opaque final header, loading cells and row cells while the table scrolls`,
  `::keeps the loading and empty rows inside the folded table frame and shows a retry on failure`,
  `ui/src/features/pull-requests/pull-requests-page.test.tsx::opens the same request panel from the first menu item`,
  `::shows action progress, blocks another submission, and reports errors on the row`,
  and `ui/src/features/issues/issues-page.test.tsx::lists forge issues with their facts and fills the goal dialog from a chosen issue`.

- Rule 135: `ui/src/features/sessions/trajectory/console-state.test.tsx::opens the summary of a finished compaction from its line, and keeps a line with no summary plain`,
  `::keeps the line of a compaction with no summary plain, with no button`,
  `ui/src/features/sessions/trajectory/text-kinds.test.tsx::draws the summary of a finished compaction as Markdown`,
  `::shows nothing for a summary of empty text, as before`,
  `::shows the error of a failed compaction, and no summary beside it`,
  `::draws the picture in the summary of a compaction, with no text section`,
  and `::shows no summary for a compaction that has none, as before`.

- Rules 30f and 33a, in `ui/src/features/models/model-table.test.tsx`:
  `shows the rank local on a locked control, with the reason`,
  `leaves gateway rows out of a bulk rank edit` and
  `offers no bulk rank for gateway rows alone, and keeps their switch`.

- Rule 134a: the criteria of 042, rules 25a and 25b.

- Rule 134: `ai-gateways-page.test.tsx::sets and clears the default from the decision model row`,
  `::can clear a stored default when its model stops being a decision model`,
  `::shows one Ariadne use pill for each selection of the row menu, with %s`,
  `::shows the Default pill in the header of the gateway that holds the default, folded or not`
  and `::updates the matching row and header when decision_model_updated arrives`.

- Rule 133, the start and the running state:
  `ui/src/features/tasks/walkthrough.test.tsx::starts no explanation of a task until a model is picked, then shows it running`,
  `::opens the picker on the model and the effort of the last start`,
  `::remembers a start whose answer comes after the reader left the panel`,
  `::offers the models of the host of the panel`,
  `::shows the daemon's sentence when a start answers 409, and keeps the pick`,
  `::keeps the pick of a start refused $order`,
  `::shows a skeleton in place of the action until the explanation is read`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::keeps the picker open from Explain again until a model is picked in it`.
- Rule 133, the control of a `done` explanation:
  `ui/src/features/tasks/walkthrough.test.tsx::keeps the accent off the control of an explanation of the head on show`,
  `::lists what the explanation ran on and its steps, and goes to the one picked`,
  `::explains with another model from the list of the steps`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::goes to the step picked in the list, with its card at the top of the box`.
- Rule 133, no row and no pane:
  `ui/src/features/tasks/worktree-browser-toolbar.browser.test.tsx::gives $state explanation no row and no pane at any width, with files $files and expanded $expanded`.
- Rule 133, the lamps:
  `ui/src/features/tasks/walkthrough.test.tsx::marks each file of the tree that a step is about`,
  `::numbers each card of a step, with a lamp and an accent edge`.
- Rule 133, the read and the event:
  `ui/src/features/tasks/walkthrough.test.tsx::offers a retry when the explanation cannot be read`,
  `::shows neither a notice nor a step bar for a change with no explanation`,
  `ui/src/events/dispatch.test.ts::patches the explanation of a %s with no refetch`,
  `::reads again an explanation whose read is under way, which would undo the patch`.
- Rule 133, the cards and their place:
  `ui/src/features/tasks/walkthrough.test.tsx::shows a step of $of as a card above its first line, with no pane of steps`,
  `::shows the card of a step at each of its anchors`,
  `::shows the card above the file for a line the diff leaves out and a file with no diff`,
  `::shows a step of no file above the file on show while the bar is on it`,
  `::moves to a step on the one blank line that replaced the text of a file`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::shows no walkthrough around the browser, in the panel and in the expanded view`,
  `::puts the card of a line that no hunk holds above the file, and brings it into view`,
  `::puts a card between two deleted lines, each beside its number, with wrap $wrap`.
- Rule 133, the navigation:
  `ui/src/features/tasks/walkthrough.test.tsx::moves from step to step with Previous and Next, stopping at each end`,
  `::counts one step in the singular`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::brings the card of each step to the top of the box that scrolls`,
  `ui/src/features/tasks/walkthrough.test.tsx::opens a path:line reference of a body at that line, and leaves an unknown path as text`.
- Rule 133, the failed and the stale states:
  `ui/src/features/tasks/walkthrough.test.tsx::shows why an explanation failed, and opens the picker to explain again`,
  `::says the change moved where the head is not the one explained, and marks the control`,
  `::marks the control of a failed explanation of an earlier head, and keeps its reason`.

- Rule 131: `ui/src/features/tasks/task-form-dialog.test.tsx::shows no inputs for a column with session, and names the column whose agent works it`,
  `ui/src/features/new/new-dialog.test.tsx::creates a task with an agent for each column that has its own`,
  `ui/src/features/tasks/workflow-steps.test.tsx::shows the shared agent and its session on a column that names another column's session`.
- Rule 130: `ui/src/features/tasks/task-card.test.tsx::shows a Stacked on badge with the upstream title`,
  `::shows the first upstream title and a count of the others, with the full list as its name`,
  `::shows no Stacked on badge when the task is stacked on nothing` and
  `::drops the Stacked on badge when task_updated empties stacked_on`;
  `ui/src/features/tasks/task-panel.test.tsx::shows the stacked badge in the header with the first title and a count, each upstream a link` and
  `::shows no stacked badge in the header when the task is stacked on nothing`.

- Rule 129: `ui/src/features/goals/goal-board.test.tsx::keeps cancel pending and reports its result for an active %s row`;
  `ui/src/features/goals/attention-blocks.test.tsx::keeps a standalone row's task dialog open when an attention block appears`;
  `ui/src/features/tasks/move-task.test.tsx::offers Move to host on the task %s`,
  `::offers edit and cancel in the menu on the task %s`,
  `::retries from a %s on the task daemon`,
  `::keeps the %s one tab stop beside its menu`,
  `::enables the item for %s: %#`,
  `::opens a picker of the ready hosts with their pressure dots, Automatic first`,
  `::posts %s to the move route`,
  `::shows the reason of a %i refusal and leaves the task as it was`,
  `::shows the new host from the event stream after a move`,
  `::closes the panel on Escape from the focus tooltip of its first button`,
  `::keeps the panel open on Escape in its open menu`,
  `::offers a task of a named host the ready hosts of that daemon, with their pressure dots`,
  `::posts a picked host of a named host's daemon to that daemon`,
  `::follows host_updated of a named host in its open picker`,
  `::drops a host of a named host from its open picker on host_deleted` and
  `::says a failed read of a named host's hosts, and reads them again on Retry`.

- Rule 81a: `release-updates.test.tsx::notifies at startup and installs a tagged release only after a click`
  `::checks a named SSH host through the connected daemon, from a list with its load and that it is held`, and
  `::checks again after 24 hours without requesting an installation`.

- Complete forms and persisted reads: `ariadne_daemon::trajectory::fold::tests::a_closed_question_keeps_the_whole_form_and_each_answer`;
  `ariadne_daemon::trajectory::fold::tests::declined_and_cancelled_forms_keep_their_schema_without_answers`;
  `ariadne_daemon::trajectory::read::tests::every_read_keeps_a_closed_form_whole` closes and reopens the store before reconstruction.
  `crates/ariadne-daemon/tests/it/trajectory.rs::a_closed_form_survives_a_daemon_trajectory_restart` checks fresh daemon HTTP state.
- Terminal forms: `ariadne_console::app::tests::a_single_form_field_does_not_repeat_the_question_message`;
  `::reopened_forms_keep_multi_select_custom_fields_and_closed_states`;
  `::a_subagent_lane_uses_whole_messages_questions_and_run_folds`.
- Desktop forms: `ui/src/features/sessions/trajectory/question-message.test.tsx`
  ("draws every field of a closed form from the trajectory alone", "reopens a %s form with multiple choices and its custom field");
  `ui/src/features/sessions/trajectory/step-detail.test.tsx`
  ("draws the steps and every field of a closed form of a subagent in its tab") checks a subagent form.
- Legacy hosts: `ariadne_console::app::tests::a_question_is_a_message_with_each_choice_its_recommended_tag_and_its_answer_as_a_user_message`;
  `ui/src/features/sessions/trajectory/question-message.test.tsx`
  ("draws an open question in turn order as a message with the head ◇ Question, its numbered choices and the recommended tag").

- Source loading follows rule 115
  (`ui/src/features/tasks/source-loading.test.tsx::shows a skeleton while the task goal loads`,
  `::shows a skeleton while the worker identity loads: %s`,
  `::shows a skeleton while the source loads in the %s`,
  `ui/src/features/tasks/source-host.test.tsx::keeps source resolution pending while the hosts load`,
  `::resolves an unknown source only after all identities answer`).

- Forms show Skeletons while remote values load (rule 116)
  (`ui/src/features/tasks/form-loading.test.tsx`,
  `ui/src/features/workflows/workflow-select.test.tsx::shows a skeleton until workflows answer`).
- Dependency summaries distinguish pending queries from failed queries (rule 116)
  (`ui/src/features/tasks/task-panel.test.tsx::shows a skeleton while dependency status loads without claiming a blocker`,
  `::shows an unknown cause when dependency status fails to load`,
  `::keeps the recorded reason of a failed task while its dependencies load`).
- A failed tunnel read ends the webhook Skeleton (rule 116)
  (`ui/src/features/repositories/repositories-page.test.tsx::ends the webhook skeleton when the tunnel cannot be read`,
  `::shows polling at once for a repository whose webhook is off, whatever the tunnel does`).
- A catalog search waits behind the Skeleton (rule 116)
  (`ui/src/features/models/pin-picker.test.tsx::keeps the catalog skeleton, not the empty message, while a search waits for the catalog`).
- Pull request controls wait for remote data (rule 116)
  (`ui/src/features/pull-requests/pull-requests-page.test.tsx::shows skeletons for refresh and repository labels until remote data answers`,
  `ui/src/features/pull-requests/hosts.test.tsx::starts no %s while box has not answered, and none once box holds the work`).

- Multi-host loading follows rules 113 and 117
  (`ui/src/hooks/multi-host-loading.test.tsx`,
  `ui/src/features/goals/hosts.test.tsx::keeps skeleton rows below answered goals until every host answers`,
  `ui/src/features/goals/goal-board.test.tsx::withholds far copies and the task count until daemon identities arrive`).

- Remote loading follows rule 113
  (`ui/src/hooks/hosts-loading.test.tsx::keeps All unresolved until the hosts answer`,
  `::shows skeletons for the host picker and local note until hosts answer`).

- Untrusted prose hides its markers and retains Markdown formatting and literal inline code
  (`ui/src/components/markdown.test.tsx::marks untrusted prose while preserving Markdown and code examples`).
- A highlight offers a tooltip on keyboard focus
  (`ui/src/components/markdown.test.tsx::offers the trust tooltip on keyboard focus`).
- Streaming keeps an open span highlighted and fenced code markers literal
  (`ui/src/components/markdown.test.tsx::updates an open untrusted span as text streams and keeps code markers literal`).
- Whole prompts retain the highlight
  (`ui/src/features/sessions/console/blocks.test.tsx::keeps untrusted text highlighted in a whole prompt`,
  `ui/src/features/sessions/console/blocks.test.tsx::preserves Markdown code boundaries in a whole prompt`).
- Daemon prompts and agent questions highlight untrusted prose
  (`ui/src/features/sessions/trajectory/trajectory-console.test.tsx::highlights untrusted text in a daemon prompt without its seat brief`,
  `ui/src/features/goals/attention-forms.test.tsx::highlights untrusted prose in an agent question`).

- Goal task cards show a remote host in its host colour and explain when it
  cannot be reached, in the label and in the card description (`ui/src/features/tasks/task-card.test.tsx::shows the colored remote host and its unreachable state`).
- A goal task list follows a `task_updated` change to its host and reachability
  without a reload (`ui/src/features/tasks/task-card.test.tsx::updates the goal task host label from task_updated without a reload`).

- Each goal-less task is a group of one row, in no goal's group, but for a
  review or babysit of rule 145
  (`ui/src/features/goals/goal-board.test.tsx::draws each goal-less task as a group of one row, in no goal's group`).
- A goal-less task's row names its host by rule 74, as a goal's task row does, `local`
  included. Where the rows name no host, the row names none for a task that runs on its own host
  (`ui/src/features/goals/goal-board.test.tsx::names a goal-less task's host in its row, as a goal's task row does`;
  `::names no host on a goal-less task's row while the goals name none`).
- Each task row of a goal names its host by rule 74, `local` included, and
  the goal line names no host
  (`ui/src/features/goals/goal-board.test.tsx::names the host in each task row of a goal, and none on the goal line`).
- A goal-less task's row names the host the task runs on, by its daemon id (rule 57a), not the host that lists it
  (`ui/src/features/goals/goal-board.test.tsx::names the host that holds the daemon id of a goal-less task, not the host that lists it`).
- A far goal-less task that its source and its worker both list is on the board once
  (`ui/src/features/goals/goal-board.test.tsx::shows a far goal-less task once, though its source and its worker both list it`).
- A `task_created` event adds a goal-less task's row, and a `task_updated` event moves a row into its goal
  (`ui/src/features/goals/goal-board.test.tsx::adds a goal-less task's row when its task_created event arrives`; `::moves a task's row into its goal when its task_updated event arrives`).
- The board shows goal-less rows with no goal, keeps them when the goals request fails, and shows the empty state alone with no goal and no task
  (`ui/src/features/goals/goals-list-page.test.tsx::shows the rows of goal-less tasks on a board with no goals at all`; `::keeps the rows of goal-less tasks when the goals request fails`; `::shows only the empty state on a board with no goals and no tasks`; `ui/src/features/goals/goal-board.test.tsx::shows only the empty state when the board has no goal and no task`).
- The header has one New menu with the three kinds, and the kind of the last create shows the `N` hint
  (`ui/src/features/goals/goals-list-page.test.tsx::shows the N chord on the kind of the last create in the New menu`).
- The task lists come in pages of short rows (rule 57b): the first screen with
  1,200 tasks on each host reads one page of each list
  (`ui/src/features/tasks/task-pages.test.tsx::reads one page of each host's tasks for the first screen, with 1,200 tasks on each`),
  a page has 200 rows and a scroll to the end loads the next one
  (`::asks for 200 rows and loads the next page when the reader scrolls to the end`,
  `ui/src/features/goals/goal-board.browser.test.tsx::reads the next page of tasks when the reader scrolls to the end`,
  `::reads no page on its own when the end is in view, and one for each press of the button`),
  a press during a read of the list loads its page after that read
  (`ui/src/features/tasks/task-pages.test.tsx::loads the page of a press that came during a read of the list, once that read ends`),
  and a change of view drops that press
  (`::drops a press that waits for a read when the reader opens another view`),
  the Active view has no page left for the tasks of ended goals
  (`::shows an old task of a live goal on the Active board, with no page left for the ended goals`),
  also once a goal ends while the board is open
  (`::takes the pages of a goal that ends off the Active board, and shows the older goal`,
  `::reads the Active board again when the reader completes a goal, before its event comes`),
  the row built from an event names the model of a task with no workflow
  (`ui/src/events/dispatch.test.ts::names the model of a task with no workflow in its row, as the daemon does, and of no other`),
  an event keeps the `live` list right
  (`ui/src/events/dispatch.test.ts::keeps an ended task of a goal in the live list, and takes out one with no goal`,
  `::reads the live lists alone again when a goal is %s, and none while a goal goes on`,
  `::keeps the tasks of a goal that is %s out of the live list when they move after it`),
  the board counts nothing it has not read
  (`ui/src/features/tasks/task-pages.test.tsx::gives no finished count and calls no goal empty while pages are left`),
  the goal panel counts every task
  (`::counts every task of a goal on its panel tab, and loads more on its list`),
  the task form and a typed search read every page
  (`::offers the tasks of every page as dependencies of a new task`,
  `::reads one page for the palette, and every page once a search is typed, past a host that fails`),
  a cancel shows on its loaded row
  (`::shows a confirmed cancel on its row at once, and puts the row back on a refusal`),
  and an older host still shows its tasks
  (`::reads a host with an older Ariadne, which answers every whole task at once`).
- A view that needs the whole task reads it alone (rules 39 and 44)
  (`ui/src/features/tasks/task-pages.test.tsx::reads the whole task of a %s once it is looked at, for its agents`,
  `::shows a skeleton for a step's agent until the whole task answers, and says when it does not`,
  `::opens the edit form over the whole task, which the row does not hold`,
  `::says that the task of the edit form could not be read, with a retry`,
  `::names a session of a task that no loaded page has by the title of its own row`,
  `::keeps the title of a session row through an event, which has none`,
  `::names the task of a sessions filter from the single task route`).
- The palette opens the New dialog on each kind, and has an entry of its own for a task in the open goal
  (`ui/src/features/command-palette/command-palette.test.tsx::opens the New dialog on its kind from %s, over an open goal too`).
- The New dialog staffs a task with no workflow with one agent and no column, and a workflow with one agent per column
  (`ui/src/features/new/new-dialog.test.tsx::staffs a task with no workflow with one agent, and one agent for each column of a workflow`),
  offers the ready hosts (`ui/src/features/new/new-dialog-hosts.test.tsx::offers the ready hosts alone to a task`),
  and clears each model with a host change (`::clears the model and the effort when the host changes, in each agent row`).
- A host change keeps the picked repository (rule 87)
  (`ui/src/features/new/new-dialog-hosts.test.tsx::runs a task of local's repository on the picked host`),
  and the daemon refuses a host that lacks it, with no task created
  (`far_tasks/source_references.rs::a_goal_less_task_is_refused_on_a_host_that_lacks_its_repository`).
- The dialog picks its repository by search
  (`ui/src/features/new/new-dialog.test.tsx::picks the one repository of a task by search`).
- A session is a task with the repository, one agent, no workflow and no goal
  (`ui/src/features/new/new-dialog.test.tsx::creates a session as a task with no goal, no workflow and no skills`),
  and the dialog shows the reason of a refused host (`ui/src/features/new/new-dialog-hosts.test.tsx::shows the daemon's reason when it refuses the host of a task`).
- The panel of a goal-less task has no goal breadcrumb or goal query, and no columns without a workflow
  (`ui/src/features/tasks/task-panel.test.tsx::draws a goal-less task by its own columns and reads no goal`; `::shows no columns for a goal-less task with no workflow`).

- Settings shows the configured address, stream state and recovery guidance: `ui/src/components/settings-dialog.test.tsx::shows the saved address and live connection state with recovery guidance`; `::announces stream changes without moving focus and gives neutral failure guidance`.
- Pinning reserves space without a scrim, and mode changes preserve content
  (`ui/src/components/pinned-inspector.test.tsx::reserves overview space only when pinned and preserves content through fallback and expansion`).
- The icon-only pin control exposes `aria-pressed`, an accessible name of
  Pin inspector or Unpin inspector, and the same text in its tooltip
  (`ui/src/components/pinned-inspector.test.tsx::shows an icon-only pin control with a tooltip, without focus buttons`).
  The icon follows the pin state
  (`ui/src/components/pinned-inspector.test.tsx::shows a pin icon while unpinned and an unpin icon while pinned`).
- Nested confirmations remain modal and own Escape
  (`ui/src/components/pinned-inspector.test.tsx::keeps nested confirmations modal and gives Escape to the dialog first`).
- A sidebar entry opens its screen with the pinned panel open, pinned and
  mounted, and a Forge tab takes it along
  (`ui/src/components/pinned-navigation.test.tsx::carries a pinned goal panel to every entry of the sidebar`,
  `::carries a pinned task panel to each screen the sidebar opens, on the same tab`).
- The carried link takes the panel's own params and no filter of the screen
  (`ui/src/routes/paths.test.ts::takes the panel's own params and leaves the screen's behind`).
- A carried session panel keeps its console draft and its focus-return target
  (`ui/src/components/pinned-navigation.test.tsx::keeps a console draft and the focus-return target of a pinned session panel`).
- A carried panel's `?tab=` stays apart from the Permissions screen's tab
  (`ui/src/components/pinned-navigation.test.tsx::keeps a carried panel's tab apart from the Permissions screen's tab`).
- An unpinned pane does not follow the sidebar
  (`ui/src/components/pinned-navigation.test.tsx::leaves an unpinned panel behind when the sidebar opens another screen`).
- A pinned goal panel stays on every screen, also after it is unpinned there,
  and an unpinned goal link still goes to the board
  (`ui/src/components/pinned-navigation.test.tsx::keeps a pinned goal panel open on every screen, and keeps it there once unpinned`,
  `::carries a pinned goal panel to every entry of the sidebar`,
  `::still sends an unpinned goal link followed from another screen to the board`).
- A carried goal or task panel shows on Sessions and filters nothing
  (`ui/src/components/pinned-navigation.test.tsx::shows a carried goal panel on Sessions without filtering the list by it`,
  `::shows a carried task panel on Sessions beside the filter the screen remembers`,
  `ui/src/routes/paths.test.ts::names a goal or task panel apart from the sessions screen's filters, both ways`).
- The sessions filter links narrow the list and open no panel
  (`ui/src/components/pinned-navigation.test.tsx::narrows Sessions by the filter in its own link, opening no panel`,
  `ui/src/routes/paths.test.ts::reads no panel from the sessions screen's filters`).
- A session picked from the list replaces a carried panel, still pinned
  (`ui/src/components/pinned-navigation.test.tsx::replaces a carried panel with the session picked from the list, still pinned`,
  `ui/src/routes/paths.test.ts::gives way to a session picked from the list and to a pull request`).
- A task from a carried goal panel opens on the board in its history entry
  (`ui/src/routes/paths.test.ts::gives its history entry to a task opened from a goal panel on the sessions screen`,
  `ui/src/features/goals/goal-panel-carried.test.tsx::opens a task made in a goal panel on Sessions on the board, filtering nothing`).
- The command palette acts on the goal or task of a carried panel
  (`ui/src/features/command-palette/command-palette.test.tsx::acts on the goal and the task of a panel carried onto the sessions screen`,
  `::offers both consoles for a task panel carried onto the sessions screen`).
- The pin stays from goal to task, back by the breadcrumb and from row to row
  (`ui/src/components/pinned-navigation.test.tsx::keeps the pin from goal to task, back by the breadcrumb, and from row to row`).
- A close keeps the pin, and the next pane opens pinned
  (`ui/src/components/pinned-navigation.test.tsx::closes a carried panel in place, and opens the next one pinned`).
- Only the Unpin control clears the pin, and the next pane opens as an overlay
  (`ui/src/components/pinned-navigation.test.tsx::opens the next pane as an overlay once the user unpins`).
- The pin, and its removal, survive an app restart
  (`ui/src/components/pinned-navigation.test.tsx::keeps the pin, and its removal, across an app restart`).
- With the pin on, a goal link followed beside a task or session pane goes to
  the board, still pinned
  (`ui/src/components/pinned-navigation.test.tsx::sends a goal link followed beside a pinned %s pane to the board`).
- With no pane open and the pin on, a goal link from another screen goes to
  the board, and a sidebar link or a Forge tab opens the bare screen
  (`ui/src/components/pinned-navigation.test.tsx::sends a goal link to the board when no pane is open, with the pin on`,
  `::opens the bare screen from a sidebar link with no pane open, with the pin on`).
- A pane opened in a narrow window with the pin on returns focus to its opener
  (`ui/src/components/pinned-navigation.test.tsx::returns focus to the opener of a pane opened in a narrow window with the pin on`).
- Close closes a pinned or carried pane outright
  (`ui/src/components/pinned-navigation.test.tsx::closes a carried panel in place, and opens the next one pinned`,
  `::still closes a carried panel in place once it is unpinned`,
  `::keeps the pin from goal to task, back by the breadcrumb, and from row to row`,
  `ui/src/routes/panel-history.test.ts::rewrites the entry in place where the one behind holds a panel too`,
  `::takes a panel off the sessions screen and leaves its filters`).


- A task card of a named host links to its panel on that host
  (`ui/src/features/tasks/task-card.test.tsx::links a local card to its panel and a remote card to its panel on its host`).
- The task panel reads a named host, its stream refreshes the task, and
  retry posts there
  (`ui/src/features/tasks/hosts.test.tsx::reads the task of a named host and refreshes it on that host's stream`,
  `::retries a failed task on the host the panel is open on`).
- The sessions screen merges hosts, and a remote session's console streams,
  takes input and cancels on its host
  (`ui/src/features/sessions/hosts.test.tsx::merges the sessions of every host, each row naming its host, and opens one on its host`,
  `::applies the picked host to the list and names no host`,
  `::titles each row from its own host when two hosts share a goal and task id`,
  `::opens the trajectory stream of a remote session on its host and sends input there`,
  `::cancels a turn of a remote session on its host and shows the host's stream result`).
- One rule shows the host of a row and a panel (rule 74): under All with a
  named host, under one pick, with a host down, under a saved pick no longer
  listed, and with only `local`
  (`ui/src/hooks/use-host-label.test.tsx::shows the host on rows and panels under All with a named host listed`,
  `::shows no host on rows under one picked host, but still on panels`,
  `::shows no host on rows when local is the picked host`,
  `::keeps the host on rows when a named host goes down`,
  `::counts a saved pick the daemon no longer lists as All`,
  `::shows no host on rows or panels with only local listed`).
- The task rows of the goals on the board follow rule 74
  (`ui/src/features/goals/hosts.test.tsx::merges the goals of every host under All, each task row naming its host and no goal line`,
  `::reads only the picked host, and names no host on its goals or tasks`,
  `::names each task's host under a saved pick the daemon no longer lists`,
  `::keeps the host of the tasks that stay when a named host goes down`,
  `::names no host on the goals or tasks with only local listed`).
- The goals board and the sessions screen say which hosts are absent or
  still loading (rule 80)
  (`ui/src/features/goals/hosts.test.tsx::says which listed host is not shown and why`,
  `::names the host that still loads while another has answered`,
  `ui/src/features/sessions/hosts.test.tsx::says which listed host is not shown and why, with host badges on the rows`,
  `::names the host that still loads while another has answered`).
- The goal and task chips keep their host, apply while it is read, and
  Clear filters removes them (rule 61)
  (`ui/src/features/sessions/hosts.test.tsx::keeps the host of a goal chip and applies it to that host's sessions under another pick`,
  `::applies the goal of a source daemon under a worker pick, and hides the sessions of other daemons`,
  `::takes the host of a goal picked in a row, and Clear filters removes both chips`).
- The board says the tasks of a host are not loaded, and its warning names the
  host (rules 58 and 75)
  (`ui/src/features/goals/hosts.test.tsx::says the tasks of a host are not loaded in its goals, and names the host, local too`,
  `::says the last read may be outdated only while one is on screen`,
  `::keeps the goals and says tasks are not loaded when every host's task read fails`,
  `::shows the goals as not loaded while every task read is pending`).
- The attention rows name their host (rule 59)
  (`ui/src/features/goals/hosts.test.tsx::names local on a local attention row under All`,
  `::lists the attention rows of every host under one picked host, each naming its host`).
- The attention list reads every reachable host, toasts name a named host,
  one host's error leaves the others, a host's first answer is silent, and an
  agents item opens its host's agents
  (`ui/src/features/goals/attention-hosts.test.tsx::counts the items of every reachable host under a pick of one`,
  `::names the host on the toast of an item of a named host`,
  `::names local on the toast of a local item while a named host is listed`,
  `::names no host on a toast with only local listed`,
  `::names the failed host with Retry, keeps the other items and keeps announcing`,
  `::raises no toast for the first answer of a host that becomes listed`,
  `::raises no toast for what a returning host raised while it was away, once its fresh answer lands`,
  `::opens the agents of a named host with the pick set to All hosts`,
  `ui/src/features/command-palette/hosts.test.tsx::opens the agents of a named host from Needs attention with the pick set to All hosts`).
- The goal panel names its host and opens its console on it
  (`ui/src/features/goals/hosts.test.tsx::names the goal panel's host, local included, while a named host is listed`,
  `::names no host in the goal panel with only local listed`,
  `::opens the console of a goal of a named host with its host`).
- The task panel and the session panel name their host
  (`ui/src/features/tasks/hosts.test.tsx::names the host of the task panel under any pick while a named host is listed`,
  `ui/src/features/sessions/hosts.test.tsx::names the host of the session panel while a named host is listed`).
- A goal, task and session of a named host keep their host (rule 77)
  (`ui/src/features/goals/hosts.test.tsx::names the host in the title of a goal that failed to load there`,
  `::names the host in the toast of a goal action on a named host`,
  `::opens the console of a goal of a named host with its host`,
  `ui/src/features/tasks/hosts.test.tsx::names the host of the task panel under any pick while a named host is listed`,
  `::names the host in the title of a task that failed to load there`,
  `::opens a dependency of a task of a named host on that host`,
  `ui/src/features/sessions/hosts.test.tsx::names the host of the session panel while a named host is listed`,
  `::names the host in the titles of a session that failed to load there`,
  `::names the host in the title of a sessions list that failed on a named host`,
  `::names the host in the title of an activity tab that failed on a named host`,
  `::reads the request link of a pull request session on the session's host`,
  `::reads the request link of a pull request row of the sessions table on its host`).
- The session rows follow rule 74 under a saved pick no longer listed
  (`ui/src/features/sessions/hosts.test.tsx::names each row's host under a saved pick the daemon no longer lists`).
- The issue rows follow rule 74
  (`ui/src/features/forge/forge-hosts.test.tsx::merges the issues of every host, and names the host of each`,
  `::names local on a local issue row under All, and keeps it when a named host goes down`,
  `::names no host on an issue row under one picked host`).
- The agents screen keeps the rows of the hosts that stay
  (`ui/src/features/agents/agents-hosts.test.tsx::makes one tab and one row of an agent and a model two hosts share, with no switcher chips`,
  `::reads local beside the picked host, and shows local's rank and switch`,
  `::shows only local when a named host goes down`).
- The palette rows name their host (rule 64), and "New task in this goal" reads the open
  goal on its host
  (`ui/src/features/command-palette/hosts.test.tsx::names local on a local row under All`,
  `::names the host of every row under one picked host`,
  `::offers a new task in the open goal on its own host under another pick`).
- The palette searches every reachable host, opens a row on its host and
  opens the console with its host
  (`ui/src/features/command-palette/hosts.test.tsx::lists the tasks of every selected host, and opens a row on its own host`,
  `::searches the hosts outside the pick too`,
  `::opens the console with the host of the open session`,
  `::opens the web console of the open session on its host, focused`,
  `::opens the console of a local task with no host`).
- The planning guide words the recorded orchestrator session, a recorded wait
  before its status, and opens it or its plan
  (`ui/src/features/goals/planning-guide.test.tsx::words a recorded %j session as %s`);
  it claims nothing without a session or after a failed read
  (`ui/src/features/goals/planning-guide.test.tsx::claims no progress when no session is recorded, and offers no button`,
  `ui/src/features/goals/planning-guide.test.tsx::says the state is unavailable when a refetch fails over cached sessions`,
  `ui/src/features/goals/planning-guide.test.tsx::says the state is unavailable when the sessions cannot be read`).
- A goal in planning leads to its plan document and offers no new task
  (`ui/src/features/goals/goal-panel.test.tsx::leads from planning to the plan document, and takes no task`,
  `ui/src/features/command-palette/command-palette.test.tsx::offers no new task in a goal that is still in planning`).
- Enabled desktop diagnostics export native shell events at their severity
  with a `tauri` target (`ui/src/telemetry/provider.test.tsx::forwards native shell logs at their level when diagnostics are enabled`,
  `ui/src/telemetry/telemetry.test.ts::exports operational info with its target and fields`).
- The workflow editor completes each comma-separated `ranks:` segment with
  every rank absent from its unordered capability band. The preview identifies
  every listed rank as an eligible model capability
  (`ui/src/features/workflows/workflow-help.test.ts::offers rank words after a comma, excluding the one the line already names`,
  `::excludes a rank already named later on the line, inserting before it`,
  `::ends a rank completion at the end of the token the cursor sits inside, in the first segment`,
  `::ends a rank completion at the end of the token the cursor sits inside, in a middle segment`,
  `::ends a rank completion at the end of the token the cursor sits inside, in the last segment`, and
  `ui/src/features/workflows/workflow-preview.test.tsx::shows every rank of a step's capability band as its own badge`).
- Goal details float over the board without a modal dialog, a click on the
  scrim closes them, and another `?goal=` swaps the open goal for that goal
  in the one pane
  (`ui/src/components/detail-panels.test.tsx::floats a goal over the board, and a click on its scrim closes the goal`,
  `::swaps the open goal for another goal the URL names`).
- An open goal leaves `<main>` alone in the shell's row, at its full width
  (`ui/src/components/app-shell.test.tsx::keeps the screen at full width behind an open goal`).
- A click on the scrim closes the pane through the same close as the close
  button
  (`ui/src/components/panel-sheet.test.tsx::closes the pane from a click on its scrim, as from its close button`).
- The close button is the last control of the pane's header, the pane opens on
  a control of its panel, and Tab from the last stop stays in the pane
  (`ui/src/components/panel-sheet.test.tsx::ends the header with the actions, the id, Pin, Expand and Close, in tab order`,
  `::opens on the first control of the panel, never on a control of the frame`,
  `::keeps Tab inside the pane while it is open`).
- A task opened from a goal replaces the goal's own session view entirely,
  mounting only the task's panel, and Escape empties the pane rather than
  falling back to the goal it replaced
  (`ui/src/components/detail-panels.test.tsx::replaces a goal's own session view with the task it names, and Escape empties the pane rather than returning to it`,
  `::unmounts the goal outright once a task replaces it, and focuses the task`).
- The task panel's breadcrumb to its goal wears the app's own focus ring and
  is the pane's first focused control once the task names its goal
  (`ui/src/components/detail-panels.test.tsx::gives the task panel's breadcrumb the app's own focus ring, once the task names its goal`).
- Closing a panel returns focus to the board link or card that opened it
  (`ui/src/components/panel-sheet.test.tsx::leaves Escape on the board alone and returns focus when the pane closes`).
- Opening a goal from the board and then its task keeps focus inside the new pane
  (`ui/src/components/pane-focus.test.tsx::keeps focus in the task pane after opening a goal from the board`).
- Closing a replacement task or returning through its goal breadcrumb preserves the first board opener
  (`ui/src/components/pane-focus.test.tsx::returns focus to the board opener after closing the replacement %s`,
  run for `task` and for `goal breadcrumb`).
- Removing an action or closing an expanded view restores focus inside the pane
  (`ui/src/components/pane-focus.test.tsx::keeps focus in the pane after confirming %s`,
  run for `Cancel goal` and for `Cancel task`,
  `::keeps focus in the pane after selecting Retry task`,
  `::keeps focus in the pane after collapsing the %s`, run for `console` and
  for `diff`).
- A pointer drag clamps and persists the pane width across a remount, and
  writes settings once, on release
  (`ui/src/components/panel-sheet.test.tsx::clamps a dragged pane width and restores it from settings on remount`,
  `::writes a dragged width to settings once, on release`).
- A pane closed in mid-drag still saves the width dragged to
  (`ui/src/components/panel-sheet.test.tsx::keeps the dragged width when the pane closes in mid-drag`).
- A double-click of the handle resets the pane to 36rem
  (`ui/src/components/panel-sheet.test.tsx::resets the pane to 36rem on a double-click of the handle`).
- The pane's scrim carries the dialog's own `SCRIM` token, not a scrim of its
  own
  (`ui/src/components/panel-sheet.test.tsx::darkens the screen with the dialog's own SCRIM token`).
- The toggle expands the docked pane to near-fullscreen, hides the resize
  handle, and a second press collapses it back to the stored docked width
  (`ui/src/components/panel-sheet.test.tsx::expands the pane to near-fullscreen and back on a second press`).
- The scrim click and Escape still close an expanded pane
  (`ui/src/components/panel-sheet.test.tsx::still closes the expanded pane from its scrim and from Escape`).
- Tab stays inside an expanded pane, over the close and toggle buttons, with
  no resize handle to land on
  (`ui/src/components/panel-sheet.test.tsx::keeps Tab inside the expanded pane, past the frame controls, with no resize handle to land on`).
- Closing an expanded pane returns focus to the board opener, the same as a
  docked one
  (`ui/src/components/pane-focus.test.tsx::returns focus to the board opener after closing an expanded pane`).
- The Dashboards screen opens its iframe on the shipped `default` dashboard
  when the URL names none — an absent or empty `?dashboard=` alike — even
  where another dashboard sorts before it, falling back to the first the
  list answers with where `default` is absent, with the daemon, the
  dashboard's name and the resolved theme on the iframe's own query string,
  and reopens it on the dashboard a `?dashboard=` in the URL names
  (`ui/src/routes/dashboards.test.tsx::opens the iframe on the shipped
  default dashboard when the URL names none, even though custom sorts
  before it, with the daemon, its name and the theme on its own query
  string`, `::falls back to the first dashboard the list answers with where
  none is named default`, `::treats an empty dashboard parameter as naming
  none, and opens the default dashboard`, `::opens the dashboard the URL
  names`); the picker lists every dashboard and switches the iframe on a
  pick
  (`::lists display names in the picker, falls back to metadata names, and
  keeps the id in the iframe`); Reset is disabled on the shipped document and enabled once
  something was saved over it, and a confirmed reset sends
  `POST /v1/dashboards/{name}/reset`
  (`::disables Reset on the shipped document, and enables it once something
  was saved over it`, `::asks before it resets a dashboard, then sends the
  reset`); an edit saved elsewhere tells the iframe to load the document
  again, through the same `postMessage` the host sends on a theme change
  (`::tells the iframe to load the document again once the shown dashboard
  is edited elsewhere`); a theme change afterwards leaves the iframe's own
  `src` untouched, reaching it only as a `postMessage`
  (`::keeps the iframe's src unchanged across a theme change, and posts the
  new theme instead`).
- The dispatcher patches a created or updated dashboard into its detail and
  refetches the lists, and drops a deleted one the same way `skill_deleted`
  and `workflow_deleted` do
  (`ui/src/events/dispatch.test.ts::patches created and updated dashboards,
  then drops a deleted dashboard`).
- The packaged webview's content security policy permits a same-origin
  frame (`ui/src/lib/tauri-config.test.ts::carries a restrictive content
  security policy`).
- The `ui/dashboard` package's own glue is tested apart from Perses, which
  is too heavy to mount in jsdom: its `DatasourceApi` answers the daemon's
  own URL for a global Prometheus and a global Loki datasource and nothing
  project-scoped
  (`ui/dashboard/src/datasource-api.test.ts`); it reads `GET` and writes
  `PUT /v1/dashboards/{name}` against a stubbed daemon, surfacing the
  daemon's own refusal message
  (`ui/dashboard/src/dashboard-client.test.ts`); it reads `daemon`,
  `dashboard` and `theme` off its own query string, defaulting the theme to
  light
  (`ui/dashboard/src/page-params.test.ts`); and it answers a same-origin
  `{type: "theme"}` or `{type: "reload"}` message and ignores any other
  origin or shape, until it is unmounted
  (`ui/dashboard/src/use-host-messages.test.ts`).
- 97 test files cover the features, the API layer and the event stream of
  `ui/`, and the glue of `ui/dashboard`; most screens are asserted in their
  own `*.test.tsx` beside them, though a few (noted under Known gap) are
  exercised only through the panels and boards that mount them.
- The sidebar lists Goals, Sessions, Forge, Repositories, Workflows, Agents,
  Skills, Permissions and Dashboards, in that order, and `#/repositories` mounts
  the repositories screen, while a screen the app dropped leads nowhere
  (`ui/src/components/app-shell.test.tsx::ends the navigation with dashboards, and lists Forge beside the other screens`,
  `ui/src/routes/router.test.tsx::mounts the repositories screen at #/repositories`,
  `ui/src/routes/router.test.tsx::leads nowhere from a screen the app no longer has`).
- The palette opens `#/repositories` on a picked repository
  (`ui/src/features/command-palette/command-palette.test.tsx::opens the repositories screen on a repository from the palette`).
- The task panel has no messages tab and no message input, reads no
  message route, and a `message_sent` event changes nothing on it
  (`ui/src/features/tasks/task-panel.test.tsx::offers no messages tab and no message input, and reads no message route`,
  `::changes no view and logs no error when the stream carries a message_sent event`).
- The agents screen gives every registry agent a tab, puts each model in the
  tab of the agent that runs it, counts each agent's catalog on its tab, and
  sends a flag edit to that agent's endpoint
  (`ui/src/features/agents/agents-page.test.tsx::gives every agent a tab, and opens on the daemon's first`,
  `::puts each model in the tab of the agent that runs it`,
  `::counts each agent's catalog on its tab`,
  `::sends the whole list, added row included, to that agent's endpoint`).
- Each agent's tab shows its icon: the SVG bundled for it (Claude, Codex,
  opencode, Gemini and Google Antigravity), else the `icon` URL of
  `GET /v1/acp-agents` (direct for the ACP registry CDN, or proxied through
  `GET /v1/acp-agents/{id}/icon` as a `blob:` URL for any other HTTP(S) host),
  else the first letter of its id. An image that
  fails to load hands over to the next source in that order, so a failed
  bundled SVG tries the icon URL, and a failed URL leaves the letter
  (`ui/src/features/agents/agent-icon.test.tsx::bundles an icon for Claude, both opencode ids, Gemini and Antigravity`,
  `ui/src/features/agents/agent-icon.test.tsx::loads external configured icons through the daemon proxy as a blob URL and revokes on unmount`,
  `ui/src/features/agents/agent-icon.test.tsx::tries the registry URL when the bundled image fails, then the letter when it fails too`,
  `ui/src/features/agents/agent-icon.browser.test.tsx::still blocks direct external image loads under the shipped img-src policy`,
  `ui/src/features/agents/agent-icon.browser.test.tsx::loads a configured external icon through the daemon proxy with no CSP violation`,
  `ui/src/features/agents/agents-page.test.tsx::draws each agent's icon beside its tab, from the registry URL where nothing is bundled`).
  The webview's `img-src` allows `'self'`, `blob:`, and
  `https://cdn.agentclientprotocol.com` and no other host
  (`ui/src/lib/tauri-config.test.ts::lets images load from the app, proxied blobs, and the ACP registry CDN alone`).
- Each model's row menu turns it on or off, and the screen says why where the
  daemon refuses (`ui/src/features/agents/agents-page.test.tsx::turns a model off`,
  `::says why, where the daemon refuses to turn a model off`) — the rule of
  011 read from the surface that acts on it.
- Refresh calls the hosts first and then `local`, and shows the ranks of
  `local` where a host's refresh failed
  (`ui/src/features/agents/agents-hosts.test.tsx::refreshes local after the
  hosts, and shows its ranks where a host's refresh failed`), the note
  follows the ranking
  (`ui/src/features/agents/agents-hosts.test.tsx::shows how far the ranking
  is, then how many models it left unranked`,
  `ui/src/events/dispatch.test.ts::keeps the ranking and reads the models
  again on model_ranking_updated`), a host's models are read again when its
  sync ends
  (`ui/src/events/dispatch.test.ts::reads a host's models again when
  host_updated says its sync ended`), and the
  tooltip names the ranking
  (`ui/src/features/agents/agents-page.test.tsx::puts the turned-off model count and ranking in the Refresh hint`).
- Refresh calls the reprobe endpoint once, reloads the agent configs, the ACP
  agents and the models, shows a pending state while it runs, and a failed
  call is toasted over tabs that keep what the daemons last listed
  (`ui/src/features/agents/agents-page.test.tsx::posts to the refresh
  endpoint once, and reloads the configs, the ACP agents and the models`,
  `::shows a pending state while the call is running`,
  `::shows an error on a failed call, and keeps the screen as it was`).
- Each model’s Rank cell shows its rank or Unranked, names what each of the
  ranks means in the Rank submenu, sends each pick as its lowercase word and
  a clear as `null` with the model's id in the body, refreshes through the
  models query key, and the screen says why where the daemon refuses a change
  (`ui/src/features/agents/agents-page.test.tsx::shows the rank of a ranked
  model, and an unranked model as unranked`,
  `::says what each rank means, in the Rank submenu`,
  `::sends %s as its lowercase word, with the id in the body`,
  `::sends null to clear a rank back to unranked`,
  `::refreshes the catalog through the models query key after a change`,
  `::says why, where the daemon refuses to rank a model`).
- The skills screen's combobox groups the shipped skills apart from the
  user's own, and marks a shipped skill somebody has rewritten with an
  "edited" badge nothing else earns
  (`ui/src/features/skills/skills-page.test.tsx::groups the shipped skills
  apart from the ones you wrote`, `::badges only a shipped skill somebody has
  rewritten`), and offers reset for the first and delete for the second and
  never the other way round (`ui/src/features/skills/skill-editor.test.tsx`)
  — the rule of 017 read from the client side.
- The orchestrator's own playbook is marked beside the built-in mark
  (`ui/src/features/skills/skill-editor.test.tsx::marks the orchestrator's own
  playbook as not a task staffing choice`), and so is `explainer`
  (`::marks the skill of the explanations as not a task staffing choice`).
- The skill editor's draft is never overwritten out from under a typing user:
  it follows the selected skill's document only while the draft still reads
  exactly what it was last set from, and holds its ground once it does not —
  through a change from elsewhere (the CLI, Reset, another window) and
  through the refetch of a save of its own alike
  (`ui/src/features/skills/skill-editor.test.tsx::follows the row when the
  document changes under it`, `::keeps a dirty draft when the row changes
  underneath it, and says so`, `::keeps text typed after a click on Save,
  once the saved document comes back`). A draft held back this way says a
  newer version is waiting, with a way to load it in the draft's place
  (`ui/src/features/skills/skill-editor.test.tsx::loads the new version on
  request, replacing the draft`).
- The skills screen asks before a dirty draft is left — by picking another
  skill from the combobox, by Back, or by a route to another screen entirely,
  such as a sidebar link — and only then: Keep editing cancels the move and
  keeps the draft, Discard carries it out, and a clean draft never asks at all
  (`ui/src/features/skills/skills-page.test.tsx::asks before switching to a
  different skill from the combobox`, `::keeps the draft and stays, on Keep
  editing`, `::discards the draft and switches, on Discard`, `::asks before
  Back leaves a dirty skill, too`, `::asks before a route to another screen
  leaves a dirty skill, too`, `::leaves a clean skill with no prompt`).
- The repository dialog requires a default workflow, refusing to register
  without one picked, and has no default landing, merge-strategy or
  landing-briefing field
  (`ui/src/features/repositories/repository-form-dialog.test.tsx::refuses to register without a workflow picked`).
- The repositories screen lists what the daemon holds and says so where a
  description is missing, and shows each repository's default workflow as a pill,
  opening that workflow when the pill is selected
  (`ui/src/features/repositories/repositories-page.test.tsx::lists what the daemon holds, and says so where a description is missing`,
  `::shows each repository workflow and opens its workflow`).
- An attention toast opens the blocked session and finishes dismissal before
  the test removes its browser environment
  (`ui/src/features/goals/attention-alerts.test.tsx::raises one toast for an agent that gets stuck on another screen`).
- Unused declared dependencies, exports only tests import, and orphan source files fail `npm run check:unused`.
- The New dialog on Goal offers a workflow picker and no landing select
  (`ui/src/features/new/new-dialog.test.tsx::shows the settings of each kind in its row`,
  `::creates a goal with the first repository's default workflow, and no title`),
  and the task form renders one staffing row per workflow column, with none
  for a goal with no workflow
  (`ui/src/features/tasks/task-form-dialog.test.tsx::renders one staffing row for each workflow column`).
- A model reference is refused unless it has text on both sides of exactly
  one colon, which is what the New dialog's and the task form's own model
  fields both reuse
  (`ui/src/features/models/model-ref.test.ts::refuses an empty model`,
  `::refuses one half on its own by showing where the other goes`,
  `::refuses a leading colon, which names no agent`,
  `::refuses a trailing colon, which names no model`).
- The picker's trigger shows the agent icon, the model and the effort, and
  asks for a model until one is chosen
  (`ui/src/features/models/pin-picker.test.tsx::shows the agent icon, the model and the effort on the trigger`,
  `::asks the user to choose a model before one is picked`).
- The popover puts a search box and a "Show disabled" switch above the
  agent, model and effort columns
  (`ui/src/features/models/pin-picker.test.tsx::puts a search box and a Show disabled switch above the agent, model and effort columns`).
  Which turned-off models it lists is spec 011's rule.
- The agent column lists each agent with a shown model, with its icon, in
  catalog order; an agent pick fills the model column with its models, each
  with its id and description
  (`ui/src/features/models/pin-picker.test.tsx::lists each agent with a shown model, with its icon, in catalog order`,
  `::fills the model column with the picked agent's models, each with its id and description`).
- A model pick fills the effort column with `auto (<default>)` and the
  model's efforts, and an effort pick completes the choice and closes the
  popover
  (`ui/src/features/models/pin-picker.test.tsx::fills the effort column from the picked model, and an effort pick completes the choice`,
  `::picks the agent's own effort as auto`).
- The popover opens on the current pin, with its agent, model and effort
  selected
  (`ui/src/features/models/pin-picker.test.tsx::opens on the current pin, with its agent, model and effort selected`).
- A search replaces the agent and model columns with one list of the
  matching models, matched by id or description, and a pick from it clears
  the search and shows the columns on that agent and model
  (`ui/src/features/models/pin-picker.test.tsx::replaces the agent and model columns with one list of every matching model, on and off`,
  `::finds a model by what its agent said about it`,
  `::clears the search on a pick and shows the columns on that agent and model`).
- The picker offers no free-text model, and a saved pin that is not in the
  catalog still shows on the trigger as it is
  (`ui/src/features/models/pin-picker-effort.test.tsx::offers no free-text row, and keeps a saved pin the catalog does not carry on the trigger`).
- The picker works with the keyboard alone, and Escape closes the popover
  and not the form dialog around it
  (`ui/src/features/models/pin-picker-effort.test.tsx::picks with the keyboard alone: search, arrows, enter`,
  `::moves across the columns with the arrow keys`,
  `::closes on Escape, and leaves the form dialog open`).
- Every form that pins a model picks it through this picker: the task form,
  the New dialog, the switch dialog, and the review and
  babysit dialogs
  (`ui/src/features/tasks/task-form-dialog.test.tsx::pins a column's model and effort through the three-column picker`,
  `ui/src/features/new/new-dialog.test.tsx::creates a goal with the first repository's default workflow, and no title`,
  `ui/src/features/sessions/session-actions.test.tsx::opens the switch dialog, posts its pin, and follows a successor`,
  `ui/src/features/pull-requests/pull-request-panel.test.tsx::starts and stops a review of a Dependabot request without a review assignment`,
  `::starts and stops babysitting a Dependabot request without a review assignment`).
- A pin is checked by its shape alone and split at its first `:`
  (`ui/src/features/models/model-ref.test.ts::takes any agent and any model, one colon apart`,
  `::refuses one half on its own by showing where the other goes`,
  `::refuses a leading colon, which names no agent`,
  `::refuses a trailing colon, which names no model`,
  `::splits at the first colon`).
- A model pin cuts its middle without cutting its effort in a panel fact and
  in a table row alike, and focus opens its whole value in a tooltip; a pin
  still wraps whole where a call site asks for that instead
  (`ui/src/features/models/model-pin.test.tsx::wraps every character of a pin without a tooltip`,
  `::keeps an effort visible beside a middle-cut model and opens the whole pin on focus`,
  `::holds a fact's pin to one line, cut in the middle, with the whole pin in its tooltip`,
  `::leaves out an empty effort and its at sign`).
- The sessions list uses the one-line pin and keeps its effort beside the
  middle-cut model
  (`ui/src/features/sessions/sessions-list.test.tsx::keeps the effort beside a middle-cut model and gives the row a whole-pin hint`).
- A listed model offers its own efforts, and an unlisted one takes free text
  (`ui/src/features/models/pin-picker.test.tsx::fills the effort column from the picked model, and an effort pick completes the choice`,
  `ui/src/features/models/pin-picker-effort.test.tsx::takes free text for a model of a known agent the catalog does not list`,
  `::takes free text for a model nothing has discovered`).
- An effort the new model does not take is cleared, one it takes travels,
  and a model with no efforts says so
  (`ui/src/features/models/pin-picker-effort.test.tsx::drops an effort the model moved to does not take`,
  `::keeps an effort the model moved to takes as well`,
  `::drops the effort of a model that takes none, and says so`,
  `::requires a model before it offers effort choices`).
- The agent activity feed shows the daemon's summary and opens and closes the
  raw payload under its row. It names a child start and terminal state, prefixes
  a child's stored events, keeps child and parent folds apart, and colors a
  running, completed, or failed child by state
  (`ui/src/features/sessions/session-activity.test.tsx::names subagent updates by their first and completed state`,
  `::prefixes child events and keeps their folds separate from other children`,
  `::colors running, completed, and failed subagents from their states`).
- The sessions screen lists every Ariadne session, and the agent, directory,
  since, until and search filters each narrow its rows; no control starts a
  session of its own
  (`ui/src/features/sessions/sessions-page.test.tsx::lists every Ariadne session when no filter is set`,
  `::narrows the rows to the sessions of one agent`,
  `::narrows the rows to the sessions under a directory`,
  `::narrows the rows to the sessions active since a day`,
  `::narrows the rows to the sessions active until a day`,
  `::narrows the rows to the titles a search matches, ignoring case`,
  `::starts no session of its own`).
- The composer grows to six lines, sends from Enter and from Send, and keeps
  a newline, a composition and a paste (rule 22b)
  (`ui/src/features/sessions/console/composer.test.tsx::starts at one line, grows with its text to six lines, then scrolls inside`,
  `::sends with Enter and the Send control, and keeps a newline, a composition and a paste`,
  `::has the plus menu on the left and Send on the right, and no other button, while %s`).
- A form question draws its message, fields and choices as written, in every
  field kind (rule 22f)
  (`ui/src/features/sessions/console/form-card.test.tsx::draws one question at a time with large choice rows`,
  `ui/src/features/sessions/console/form-questions.test.ts::reads each field of the schema with its choices as the agent wrote them`).
- A form question is sent as accept with its content, or dismissed as decline,
  on its own route (rule 22f)
  (`ui/src/features/sessions/console/form-card.test.tsx::sends the answers as accept with the content of the form`,
  `::sends decline when the user dismisses the question`,
  `::shows a failed answer on the card and lets the user try again`).
- The attention strip answers a one-field single-select form in place, and
  shows the console's full form card for any other (rule 59)
  (`ui/src/features/goals/attention-forms.test.tsx::answers a form of one single-select question in place`,
  `::shows the full form card for a form of several questions`).
- A refused message keeps its text with Retry and Edit, and the newer draft
  (rule 22d)
  (`ui/src/features/sessions/console/composer.test.tsx::keeps a refused message with Retry, and Retry sends the same text without touching the draft`,
  `::returns a refused message for editing in front of the newer draft`,
  `::keeps a refused message, with Retry and Edit, when the console is unmounted and mounted again`,
  `::shows in the replacement pane a send that fails after the console was expanded`).
- A suggestion completes the command's first word and keeps the text after it
  (rule 23c)
  (`ui/src/features/sessions/console/composer.test.tsx::completes a suggestion by keyboard or click and keeps the text after the command`).
- The plus menu inserts a command for editing, offers Resume only when the
  session ended and Switch only where it can, and
  copies the loaded transcript of the view shown (rule 22e)
  (`ui/src/features/sessions/console/composer.test.tsx::cuts a long command name and the copy label in the menu, whole on hover, with no sideways scroll`,
  `::inserts a menu command in front of the draft for editing, and hands the composer focus`,
  `::picks a menu entry with the keyboard`,
  `::completes a suggestion on a click, keeping the composer's focus`,
  `::offers Resume only once the session has ended, and resumes through the existing route`,
  `::hides Resume while the session is live, and Switch where it cannot switch`,
  `::keeps a draft of only spaces and newlines when a menu command is inserted`,
  `::opens the switch dialog from the menu`,
  `::copies only the loaded transcript of the view shown, and names that scope`,
  `::omits global fold actions from the menu`).
- Code in the console and in Markdown is a `CodeBlock`: a fence names its
  language, the highlight loses no text, and one light frame holds a fence
  (rule 23a2)
  (`ui/src/lib/highlight.test.ts::names a language by its fence or its extension, and labels it`,
  `::leaves a name the data does not know, or plain text, unknown`,
  `::leaves a fence named after an object property unknown`,
  `::loses no text`,
  `::colours a JSON property name and a string value differently`,
  `::colours Markdown headings, emphasis, links and fences`,
  `::colours HTML tags and attributes`,
  `::keeps a Python triple-quoted string as one string token`,
  `::keeps a shell heredoc as one string token`,
  `::colour by the light and the dark style of the task diff viewer`,
  `ui/src/components/code-block.test.tsx::shows the plain text first and the same text highlighted once the grammar loads`,
  `::shows a language the data does not know as plain text with no label`,
  `::shows a fence named after an object property as plain text`,
  `::keeps the tints of a diff's added, removed and hunk-header lines`,
  `::draws a fence in one light frame, its label and an icon-only Copy on one caption line`,
  `::draws a captioned block bare, under a caption that names the section and the language`).
- The console retains a session's draft, folds and place apart per daemon and
  session, and keeps one open stream while shown (rule 99g)
  (`ui/src/features/sessions/console/composer.test.tsx::brings a session's draft back after the console is unmounted`,
  `::keeps each daemon's and each session's state apart`,
  `::keeps a named host's state when its address changes, and gives the host's reason while it is down`,
  `::holds one open stream for the console shown, and none once it is hidden`).
- The transcript follows the end, or holds the block at its top edge at its
  offset. Only the reader's scroll up, an open, a close, a cursor move, a
  reveal and a text selection stop the follow, and only a scroll down to the
  end, `Jump to latest`, End and a send start it again. The head of a block
  that opens or closes keeps its place. `New output` comes from the agent's
  events, and an open step detail stays open when its step ends (rules 96 to
  96j). A return in the same app run puts back the place, and a pane mounted
  again brings back each open run, group and step detail (rules 99g and
  99h). Each is proven in Chromium and WebKit
  (`ui/src/features/sessions/trajectory/transcript-follow.browser.test.tsx::stops the follow at once on a wheel turn up of one pixel, and the view never returns to the end by itself`,
  `::keeps the follow when the box moves with no input of the reader`,
  `::starts the follow again on a scroll down to within 2 px of the end, and not 3 px from it`,
  `ui/src/features/sessions/trajectory/transcript-hold.browser.test.tsx::holds the block at the top while a block above shrinks and one under grows by as much`,
  `::keeps the head of a run in place as it opens, and makes no move to show its body`,
  `::rests at the end and follows where a close leaves the transcript too short to hold the head`,
  `ui/src/features/sessions/trajectory/transcript-restore.browser.test.tsx::shows Jump to latest while the view does not follow, and New output once the agent writes`,
  `::puts back the top block at its offset, Jump to latest and New output in a pane mounted again, through Expand and Collapse`,
  `ui/src/features/sessions/trajectory/console-state.test.tsx::brings back each open run, group and step detail through expand and collapse`,
  `::keeps a step detail the reader opened open, and in place, when its step ends`).
- A prompt and a developer prompt render as
  Markdown, with a single newline kept and a fence a `CodeBlock` (rule 21)
  (`ui/src/features/sessions/console/blocks.test.tsx::renders a prompt as Markdown: headings, task lists, a fenced block, and a single newline still breaks`,
  `::renders a developer prompt as full Markdown under its head row`,
  `::draws <kbd> in a prompt as a kbd element, and leaves other raw HTML as text`).
- The console expands into a near-fullscreen modal and collapses back, and
  ⌘Escape moves focus to the Close button (rule 23)
  (`ui/src/features/sessions/trajectory/console-state.test.tsx::keeps the draft, the scroll place and the open folds through expand and collapse`,
  `ui/src/features/sessions/trajectory/trajectory-console.test.tsx::moves the keyboard to the pane's Close button on ⌘Escape, and closes nothing`,
  `ui/src/components/panel-sheet.test.tsx::leaves Escape on the board alone and returns focus when the pane closes`).
- The status row cuts a multiline tool name to its first line, whole on hover,
  with the tokens after the turn (rule 99b)
  (`ui/src/features/sessions/console/status.test.tsx::shows only the first line of a multiline tool name, whole on hover`).
- The blocked banner says where to answer, says to resume an agent that is
  gone, and shows for no other reason
  (`ui/src/features/sessions/session-blocked-banner.test.tsx::says what a permission prompt is waiting for, and where to answer it`,
  `::points a question at its message in the console`,
  `::says the agent is gone rather than pointing at the console`,
  `::stays out of the way of every other reason`).
- The typed chords stand aside for a session console's input box, a
  textarea
  (`ui/src/lib/shortcuts.test.ts::is true for form fields, the console's textarea included`,
  `ui/src/components/keyboard-shortcuts-dialog.test.tsx::says what the two vocabularies are, since neither is guessable`).
- ⌘K opens the command palette from a text field and from a session's
  console alike, and does nothing while a dialog is up
  (`ui/src/hooks/use-global-shortcuts.test.tsx::opens the palette on ⌘K from a text field`,
  `::opens the palette on ⌘K from a session's console`,
  `::does nothing on ⌘K while a dialog is up`).
- The cheat sheet lists ⌘Escape
  (`ui/src/components/keyboard-shortcuts-dialog.test.tsx::lists every chord, screen by screen`).
- The Permissions screen's card renders the enabled switch, the gateway and
  model selects and the two thresholds, and nothing of an install
  (`ui/src/features/permissions/permissions-page.test.tsx::renders the
  switch, the gateway and model pickers and the thresholds, and nothing of an
  install`).
- The card's header is one row with the title, the state badge, the enabled
  switch and the test button, and carries no description line any more
  (`ui/src/features/permissions/permissions-page.test.tsx::puts the title,
  the badge, the switch and the test button in one header row`, `::drops
  the old description line under the title`).
- The gateway select sends the gateway and clears the model, the model select
  offers decision models alone, and each says why it offers nothing
  (`ui/src/features/permissions/permissions-page.test.tsx::the gateway and
  model pickers > sends the gateway picked, and clears the model of the one
  before`,
  `::the gateway and model pickers > offers the decision models of the gateway
  alone, and sends the one picked`,
  `::the gateway and model pickers > asks for a gateway first, and says where
  none is registered`,
  `::the gateway and model pickers > keeps the selected model on screen and
  says why the gateway lists none`,
  `::the gateway and model pickers > says that a gateway lists no decision
  model`).
- The card names the model in use, and "Use the default" clears the own
  selection
  (`ui/src/features/permissions/permissions-page.test.tsx::the default
  decision model > names the model in use and says that it is the default`,
  `::the default decision model > names its own model, and clears the
  selection on Use the default`,
  `::the default decision model > says that no model is in use without a
  selection and a default`,
  `ui/src/features/permissions/permissions-hosts.test.tsx::shows each host's
  own state and choice, with the settings on local's card alone`).
- The switch sends `enabled` alone, and a refusal leaves it off
  (`ui/src/features/permissions/permissions-page.test.tsx::the enabled
  switch > sends enabled: true the moment it is turned on`,
  `::the enabled switch > toasts the daemon's own message on a refusal, and
  stays off`).
- The allow and deny thresholds render as one range control: a two-handle
  slider over the three coloured zones with labels Allow, Ask and Deny in a
  row above the track, positioned at each zone's center and hidden where its
  own zone is too narrow, and both number inputs in one row below it — a green
  dot for the allow input, a red dot for the deny input — each named for the
  threshold it holds and showing the row's own value to four fixed decimals,
  settled on mount, after a drag and after a commit, and left alone while
  typed into. The control has no tick row and no description, so it is
  visibly shorter than before
  (`ui/src/features/permissions/threshold-range.test.tsx::shows the track's
  three zones and the handles named for what they hold`,
  `::shows the two number inputs, named and valued to four decimals for the
  row they hold`,
  `::shows a zone-coloured dot beside each input's label`,
  `::puts both inputs in one row below the track, not under the handles`,
  `::keeps the danger readout inside the card at either end of the track`,
  `::formats an input to four decimals on first render, after a drag, and
  after a commit, but not while typing`,
  `::positions zone labels at the center of each zone and updates them when
  thresholds move`,
  `::hides only the narrow zone label`).
  The drag proof fixes the control's border and padding as well as its
  rectangle: moving from x=60 to x=62 on a 200px track takes 0.3000 to
  0.3100, independent of jsdom's default computed borders.
- A handle released at a new value, or a number field left or Entered, sends
  only the field that changed, clamped to 0–1, up to four decimals; neither
  handle can reach or pass the other; each thumb has `aria-valuetext` with the
  value to four decimals (for example "Allow threshold 0.3000")
  (`ui/src/features/permissions/threshold-range.test.tsx::a handle released
  at a new value > sends one PUT with only the allow field`,
  `::a handle released at a new value > sends one PUT with only the deny
  field`,
  `::a handle released at a new value > does not let the allow handle reach
  or pass the deny handle`,
  `::a handle released at a new value > does not let the deny handle reach
  or pass the allow handle`,
  `::an input left or Entered > sends one PUT with only the allow field, four
  decimals kept`,
  `::an input left or Entered > sends one PUT with only the deny field, on
  Enter`,
  `::clamps a typed allow value of 5 to 1 before sending`,
  `::clamps a typed deny value of -1 to 0 before sending`,
  `::gives each thumb an aria-valuetext with the value to four decimals`,
  `ui/src/features/permissions/permissions-page.test.tsx::sends the allow
  threshold typed, once the field is left`,
  `::sends the deny threshold typed, once the field is left`).
- The range control takes an optional danger marker on its track, taller than
  the track so it reads over the zone colours, drawn with its own accessible
  label formatted to four decimals and that same value written beside it
  (`ui/src/features/permissions/threshold-range.test.tsx::draws no danger
  marker where none is set, and one labelled with its value to four decimals
  where it is`).
- A refusal of any of the above is toasted with the daemon's own message, and
  a threshold's refusal puts the value back to the row the daemon still holds
  (`ui/src/features/permissions/permissions-page.test.tsx::the enabled
  switch > toasts the daemon's own message on a refusal, and stays off`,
  `::toasts the daemon's own message on a refused threshold, and puts the
  value back`,
  `ui/src/features/permissions/threshold-range.test.tsx::toasts the daemon's
  own message on a refusal, and puts the value back`).
- `ai_permissions_updated` replaces the cached settings row whole, so a card
  that read `unavailable` reads `ready`, and an AI gateway event reads the row
  again
  (`ui/src/events/dispatch.test.ts::ai permissions events > replaces the
  cached status whole, so a card that read unavailable reads ready`,
  `::AI gateway events > patches an updated gateway and rereads its models,
  then drops a deleted one`).
- Editing a test request sends the typed values, trims and drops empty option
  and location lines, and sends `null` for an empty Kind or Workspace;
  invalid JSON shows a field error and disables Test
  (`ui/src/features/permissions/ai-test-panel.test.tsx::sends manually edited title, kind, options and locations one per line`,
  `::shows a field error on invalid JSON and disables Test`). These typing
  proofs wait for the dialog's opening focus to reach Examples before editing,
  so its deferred focus cannot interrupt the simulated keystrokes under load.
- The board draws each task as one row of one list, the rows of a goal in its
  group, and counts them; Active hides terminal tasks without changing
  progress
  (`ui/src/features/goals/goal-board.test.tsx::draws each task as one row of one list, the rows of a goal in its group, and counts them`,
  `::hides terminal tasks under Active while preserving progress`).
- The board has no frame, and its Tasks heading shows the count as a badge
  (`ui/src/features/goals/goal-board.test.tsx::draws the board with no frame, and the count as a badge beside the Tasks heading`).
- An attention item is a block below the task row or goal line it names:
  below each task it names or whose session it names, one below each of many
  tasks, below the goal line for the goal or a session with no task, below the
  row of a task with no goal, and none under a folded goal, whose line keeps
  the badge
  (`ui/src/features/goals/attention-blocks.test.tsx::shows a block below the row of the task an item names, and none below the others`;
  `::shows a block below a task whose session an item names`;
  `::shows one block below each task an item names, and one if it names a task and its session`;
  `::shows a block for the goal, or for a session of the goal with no task, directly below the goal line`;
  `::shows a task with no goal its blocks below its row`;
  `::shows no block under a folded goal, and its goal line keeps the attention badge`).
- A block draws the content of a drawer row and keeps every link and button
  in the tab order
  (`ui/src/features/goals/attention-blocks.test.tsx::draws the content of a drawer row: summary, action, age, links, target and Dismiss`;
  `::keeps every link and button of a block in the tab order`).
- A block of a form of one single-select question answers it with one button
  for each choice, and a block of any other form shows the console's form card
  (`ui/src/features/goals/attention-blocks.test.tsx::answers a form of one single-select question from its block with one button per choice`;
  `::shows the form card of a form of another shape in its block`).
- The blocks read only the shared list, also while its read is incomplete
  (`ui/src/features/goals/attention-blocks.test.tsx::shows blocks from the shared list while the read is incomplete`;
  `ui/src/features/goals/attention-incomplete.test.tsx::retains known items and their board badges while reporting an incomplete read`).
- A cost shows beside each token figure, an estimate has its mark and its
  words, and an empty cost shows nothing (rule 31a)
  (`ui/src/lib/format.test.ts::spells %s the way the CLI spells it`,
  `::marks an estimate, and spells nothing for an empty cost`,
  `::spells nothing for a host whose daemon keeps no cost`;
  `ui/src/components/token-figure.test.tsx::shows the cost after the tokens, and names it`,
  `::marks an estimate, and says it in the name and in the hint`,
  `::says no estimate in the hint of a cost that is not one`,
  `::shows no figure, no zero and no hint line for an empty cost`;
  `ui/src/features/goals/goal-board.test.tsx::shows the input, the cached share and the output of a task, the cost in its own column, and a dash for no cost`;
  `ui/src/features/tasks/task-card.test.tsx::shows the cost beside the tokens of a card, and says it to the link's description`,
  `::shows no cost figure on a card whose cost is empty`;
  `ui/src/features/sessions/sessions-page.test.tsx::shows the cost beside the tokens of a session, and no figure for an empty one`;
  `ui/src/features/sessions/session-detail-view.test.tsx::shows the cost beside the tokens of the session panel`).
- In a browser, a card from 16rem up, with a pull request link and the widest
  figure, keeps the figure and its cost whole, and a wide card draws them on
  one line (rules 31a and 39)
  (`ui/src/features/tasks/task-card.browser.test.tsx::keeps the whole figure and cost of a %s card`,
  `::draws the cost on the line of the tokens where the card has room`).
- The groups sort by band, newest change first, goal-less tasks by the same
  rule
  (`ui/src/features/goals/goal-board.test.tsx::sorts the groups: what needs the user, then live, then finished, newest change first`;
  `::lifts a goal with a failed task, and leaves one with a stalled task in its place`).
- Finished, cancelled and failed cards use their status borders
  (`ui/src/features/tasks/task-card.test.tsx::outlines a %s task with its status color`).
- A goal line is one line of chevron, title link, status, `done/total`,
  orchestrator badge, tokens and cost over the rows of its goal, shown at rest,
  with no background, border or frame; a folded goal is the goal line with
  its summary; a goal with no shown task is the goal line and one muted
  state line, and unfolding to it leaves the keyboard on the chevron
  (`ui/src/features/goals/goal-board.test.tsx::puts one goal line over the rows of its goal, shown at rest: toggle, title link, status, progress and tokens`,
  `::shows the orchestrator's attention badge on the goal line`,
  `::folds a finished goal to its goal line with the summary, and no border`,
  `::draws a goal with no shown task as its goal line, then one muted line with the state`,
  `::hands the keyboard to the fold button when unfolding leaves a goal with no shown task`).
- The task panel of a stepped task draws one workflow section in place of
  its old Agents fact and step strip: every column on the track, each with
  its agent's skills, model and session under its name, and no description
  (`ui/src/features/tasks/task-panel.test.tsx::shows workflow agents by column`,
  `ui/src/features/tasks/workflow-steps.test.tsx::draws every column on the track with its agent's skills, model and session under it`).
- A pending task's columns are all pending, an in-progress task's own
  column is current with the ones behind it done, and a finished task's
  columns are all done
  (`ui/src/features/tasks/workflow-steps.test.tsx::marks every column pending for a task that has not started, in the pending colour`,
  `::marks the columns behind the current one done, and the rest ahead, in their own colours`,
  `::marks every column done for a finished task, in the completion colour`).
- The task form maps one agent to every workflow column, prefilled with the
  column's skills, and sends the complete staffing on create and on update
  (`ui/src/features/tasks/task-form-values.test.ts::maps one workflow agent for every column`,
  `::sends the complete workflow staffing on create and update`,
  `ui/src/features/tasks/task-form-dialog.test.tsx::renders one staffing row for each workflow column`).
- A screen's name appears once, as the header's only `h1`, with that screen's
  own actions at the header's end, and the shell renders no footer of its
  own — the sidebar's last child is the daemon connection status, whose click
  still opens the logs drawer
  (`ui/src/components/app-shell.test.tsx::shows the screen's name once, as
  the header's only h1, with its actions at the header's end`,
  `::renders no footer, and ends the sidebar with the connection status,
  whose click opens the logs drawer`).
- The shell renders controls inline when they fit. The Goals header contains
  Group and Tree, and the board has none
  (`ui/src/components/app-shell.browser.test.tsx::places the Goals view controls inline and leaves the board clear`).
- At narrow widths, one Filters popover holds the overflow. Its count covers
  only active folded filters. New stays inline
  (`ui/src/components/app-shell.browser.test.tsx::folds the controls by available width and counts active folded filters`,
  `::applies a nested Sessions filter from the fold and preserves the URL`).
- The header stays one row high down to the narrowest board, including when
  the inspector is pinned
  (`ui/src/components/app-shell.browser.test.tsx::keeps the header one row high as the window and pinned inspector change width`).
- The Goals title and the fixed controls fit in the header at each width
  (`ui/src/components/app-shell.browser.test.tsx::fits the Goals title and fixed controls at intermediate widths`).
- The Goals and Agents titles show whole from the narrowest header up, with
  two-digit attention counts
  (`ui/src/components/app-shell.browser.test.tsx::shows the whole %s title from the narrowest header up with %i blockers`).
- A control with an open popup keeps its place while its value settles, and
  folds after the popup closes
  (`ui/src/components/app-shell.browser.test.tsx::keeps the open Directory filter anchored as its value settles`).
- The Sessions header has search, the filter triggers, Clear filters and the
  count with its loading Skeleton. Changing a folded filter still writes its
  URL parameter and preserves the search
  (`ui/src/features/sessions/sessions-page.test.tsx::places the Sessions search, filters, clear button and count in the header`,
  `ui/src/components/app-shell.browser.test.tsx::applies a nested Sessions filter from the fold and preserves the URL`).
- Both Forge headers show text and repository filters. Pull requests also
  shows Whose requests and the Refresh Skeleton, and Issues shows Assigned to me
  (`ui/src/features/pull-requests/pull-requests-page.test.tsx::places the Pull requests filters in the header`,
  `ui/src/features/issues/issues-page.test.tsx::places the Issues filters in the header`).
- Agents shows Add agent, Refresh and the current tab's model filters in the
  header, and the Learned filter and its Skeleton show only on Learned
  (`ui/src/features/agents/agents-page.test.tsx::places Add agent, Refresh and the shown tab's model filters in the header`,
  `ui/src/features/permissions/permissions-page.test.tsx::places the loading repository filter and its select in the header only on Learned`).
- The model filters say what they hold in the filter itself, with no label
  (`ui/src/features/models/model-table.test.tsx::says what each filter holds in the filter itself, with no label beside it`).
- Skills and Workflows place their named pickers and loading Skeletons in the
  header. A pick still selects the document in the URL and opens its editor
  (`ui/src/features/skills/skills-page.test.tsx::places the Skill picker and its loading skeleton in the header`,
  `::puts a picked skill in the URL and opens its document`,
  `ui/src/features/workflows/workflows-page.test.tsx::places the Workflow picker and its loading skeleton in the header`,
  `::puts a picked workflow in the URL and opens its editor below the combobox`).
- A `PageHeader` gives the title its tooltip and sends filters and actions
  to the shell through `PageHeaderContext`. Without the shell, the filters
  and actions render in place
  (`ui/src/components/page-header.test.tsx::shows its description as the tooltip of the shell's header title`,
  `::renders its actions in place, with no heading, when there is no shell to hand them to`,
  `::renders filters in place when mounted without the shell`).
- On macOS, a click on an inactive window operates the control under the pointer
  (`ui/src/lib/tauri-config.test.ts::lets the first click operate a control on an inactive window`).
- The rail drops the wordmark for the mark alone, and the connection status
  for the dot alone, each named by its own tooltip
  (`ui/src/components/app-shell.test.tsx::replaces the wordmark with the
  mark alone in the rail, next to the status dot`,
  `ui/src/components/connection-status.test.tsx::shows the dot alone in the
  rail, named by a tooltip instead of a label`).
- The task panel's sessions table names a row by its agent's workflow step
  title, falls back to the step id where the workflow no longer names one,
  and names nothing for a row with no staffed agent
  (`ui/src/features/tasks/task-sessions.test.tsx::names a session row by the
  title of its agent's workflow step`, `::names no step for a session with
  no staffed agent`, `::falls back to the step id where the workflow no
  longer names its title`,
  `ui/src/features/sessions/sessions-list.test.tsx::names a row by its
  workflow step where the caller gives one, and names none where it gives
  none`).
- The Task workflow table of the pull request panel names a row by the same
  step title, with a Skeleton while the goal loads
  (`ui/src/features/pull-requests/pull-request-panel.test.tsx::names each task
  workflow session by the title of its agent's workflow step`).
- The History tab renders a transition's reason as Markdown: lists, inline
  code and links, a link opening outside the app
  (`ui/src/features/tasks/task-history.test.tsx::renders a transition's
  reason as Markdown`).
- The History tab lists the most recent transition first
  (`ui/src/features/tasks/task-history.test.tsx::lists the most recent
  transition first`).
- The History tab folds an older reason of several lines to its first line,
  and a click opens the rest
  (`ui/src/features/tasks/task-history.test.tsx::folds an older report of
  several lines to its first line, and opens it on a click`).
- The History tab marks a move to an earlier column "Sent back", and names
  the new status of a change inside one column
  (`ui/src/features/tasks/task-history.test.tsx::marks a move back to an
  earlier column as sent back, and a move forward as not`, `::names the new
  status of a task that changes status inside one column`).
- On Linux every scroll area is restyled thin and in theme colours, scoped to a
  `data-platform="linux"` marker that macOS and Android never get
  (`ui/src/lib/platform.test.ts::marks <html> on Linux and leaves macOS and Android unmarked`,
  `::styles scrollbars only under the Linux marker, with both the standard and the WebKit forms`).
- A form dialog's fields and the expanded diff keep right-hand padding for the
  scrollbar, independent of `scrollbar-gutter` support
  (`ui/src/components/form-dialog.test.tsx::keeps room on the right for a Linux scrollbar, whatever the engine supports`,
  `ui/src/features/tasks/task-diff.test.tsx::keeps room on the right of the expanded diff for a Linux scrollbar`).
- The tree shows each changed file's added and removed lines, read once from
  `--stat` of the whole change, says a binary file is binary, and keys a
  renamed file by its new path, and a file whose name git quotes, as it does
  for a UTF-8 name, by the name the tree gives it
  (`ui/src/features/tasks/worktree-browser.test.tsx::shows each changed file's added and removed lines, read once for the whole change`,
  `::says a binary file is binary in the tree, and counts a renamed file under its new path`,
  `ui/src/features/tasks/worktree-tree.test.ts::reads the counts of each file, one line to each + and -`,
  `::keys a renamed file by its new path, in both forms git prints`,
  `::marks a binary file`,
  `::names a file git quotes for its UTF-8 characters by the text the tree gives it`,
  `::names a file that is not UTF-8 or starts with a quote as the tree quotes it`,
  `::names a renamed file by its new path, as git prints a rename that needs quoting`,
  `ui/src/features/tasks/worktree-browser.test.tsx::counts a file whose name git quotes in its stat, such as a UTF-8 name`).
- The worktree browser folds the tree by directory, marks each change, counts
  the changed files, filters by name and steps through the files, wrapping
  (`ui/src/features/tasks/worktree-browser.test.tsx::folds the entries by directory, marks each changed file and counts them`,
  `::marks a renamed file with the path it had`,
  `::filters the tree by name and steps from one file to the next, wrapping`).
- It opens a changed or a deleted file's diff alone, read with its path, and
  an unchanged file's contents by its extension, and says a binary or a
  truncated file has no text to show
  (`ui/src/features/tasks/worktree-browser.test.tsx::opens a changed file's diff alone, read with its path`,
  `::opens a deleted file's diff`,
  `::opens an unchanged file's contents, highlighted by its extension`,
  `::says a binary file is binary and shows no text`,
  `::says a truncated file is too large and shows no text`,
  `ui/src/lib/highlight.test.ts::names the language of a file by its path`).
- It shows the changed files by default and the whole tree on a toggle, and
  has no Raw toggle
  (`ui/src/features/tasks/worktree-browser.test.tsx::shows the changed files by default and the whole tree on a toggle`,
  `::has no Raw toggle, and never reads the whole diff`,
  `::keeps an open unchanged file on show when the toggle goes back to Changed only`,
  `::shows its empty state when the change empties`,
  `::opens another task in its own default view`).
- A file of more than 3000 lines and text that is no file diff show as plain
  text
  (`ui/src/features/tasks/worktree-browser.test.tsx::holds back a file of more than 3000 lines, and shows it as plain text on Show anyway`,
  `::shows text that is no file diff as plain text, above the file where there is one`,
  `::shows a response of $what as plain text, whole`,
  `::shows the text after a hunk that is no part of it, above the lines of the file`).
- The diff editor draws the rows that git wrote, each with its number
  (`ui/src/features/tasks/diff-editor.test.tsx::draws the rows of the hunks among repeated lines, with each block at its own`,
  `::draws the deleted lines at the end of a hunk above the header of the next one`,
  `::draws each hunk of deleted lines alone under its own header`,
  `::keeps one row for each line that ends in a carriage return`,
  `::marks what changed within the lines of one change`,
  `::numbers both sides, and leaves the added lines out of the old one`).
- A card stands at its line of the diff, as wide as the part that shows, and a
  new one leaves the editor and the reader's place as they are
  (`ui/src/features/tasks/diff-editor.test.tsx::draws a block above or below its line, on either side, and under the header of its hunk`,
  `::draws a block between two lines of a deleted file`,
  `::takes new blocks in the editor it has`,
  `::moves and removes the blocks among deleted lines, and leaves the lines`,
  `::draws a block at a deleted line with nothing after it`,
  `::keeps both sides of a change to or from one blank line`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::puts a step and a thread at the deleted line of the hunk among repeated lines`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::keeps the reader's place when a comment arrives late $where`,
  `::keeps a card as wide as the diff that shows, at $width px with wrap $wrap`).
- It opens a path at a line range on a side, marks it and scrolls it into
  view in the box that scrolls, and opens again for a new ask
  (`ui/src/features/tasks/worktree-browser.test.tsx::opens a changed file at a line range of the new side and marks it`,
  `::opens an unchanged file at a line range, on the whole tree, and scrolls it into view`,
  `::opens a file again for a new ask`,
  `::scrolls to the same range again when the same ask comes a second time`,
  `::marks the same range of a diff again when the same ask comes a second time`,
  `ui/src/features/tasks/worktree-browser.browser.test.tsx::brings the opened line range into view in the box that scrolls`).
- A `409` shows the daemon's words for a task and the caller's state where
  one is given, a Skeleton shows until the tree answers, and a branch with no
  change says so
  (`ui/src/features/tasks/worktree-browser.test.tsx::shows the daemon's own words while the branch does not exist yet`,
  `::shows what the caller says in place of the daemon's words on a 409`,
  `::shows a skeleton until the tree has answered`,
  `::shows what the caller says when a later file read answers 409`,
  `::says there are no changes when the branch has none yet`).
- A pull request's change is read under its own route on the panel's host
  (`ui/src/features/tasks/worktree-browser.test.tsx::reads a pull request's change under its own route, on the host it names`).
- The task panel's Diff tab keeps up with the branch from the event stream: the
  tree and the open file are read again when the branch head moves or the
  task transitions, and another task's event leaves them alone
  (`ui/src/features/tasks/task-diff.test.tsx::refetches the tree and the open file when the daemon says the branch head moved`,
  `::leaves the diff of another task alone`,
  `::refetches the tree and the file when the task itself transitions, since landing moves the diff`,
  `::refetches an open unchanged file when the branch head moves`,
  `ui/src/events/dispatch.test.ts::refetches the diff of one file, the tree and each file read when the head moves`,
  `::refetches the diff when the task lands, because it then diffs the merge commit`,
  `::reads every request again on pull_requests_changed, and no worktree`).
- A session event of a pull request reads its details, the lists and the
  explanation again, and `pull_requests_changed` reads every one; neither
  reads a tree, stat, diff or file that has its answer, but each reads a
  failed one again
  (`ui/src/events/dispatch.test.ts::reads the request and the lists again on %s, and not its worktree`,
  `::reads every request again on pull_requests_changed, and no worktree`,
  `::reads again a worktree read that failed`).
- A pull request's Diff tab reads the tree, stat, diff and files again when
  it opens and when the head or the base moves, and not while both stay
  (`ui/src/features/pull-requests/pull-request-panel.test.tsx::reads the change once, and not again while its head and base stay`,
  `::reads the tree, stat, diff and files again when the %s moves`,
  `::reads the change again when its tab opens again`).
- The expanded diff carries the tree beside the file, with the filter, each
  file's counts and the Previous and Next buttons, keeps the file picked, and one that becomes empty while expanded stays in the dialog
  with its empty state and no tree; nothing is marked as viewed
  (`ui/src/features/tasks/task-diff.test.tsx::filters the expanded diff's tree by name and shows each file's counts`,
  `::keeps the picked file when the diff moves into the expanded view`,
  `::steps to the next file, wrapping to the first from the last`,
  `::steps to the previous file, wrapping to the last from the start`,
  `::shows the empty state without a tree when the open expanded diff becomes empty`,
  `::shows the tree beside the file in the compact view too`).
- The expanded diff fills the window less its margin for a short file and for a
  long one, and the file scrolls inside it
  (`ui/src/features/tasks/worktree-browser.browser.test.tsx::fills the window with the expanded view, whatever the length of the file`).
- The pull request panel's Diff tab mounts the browser on the request. On
  a `409` it says that the repository holds no commit of the request, with Start
  review beside it. On a `502` it shows the daemon's reason. It reads nothing for a request Ariadne holds no row of
  (`ui/src/features/pull-requests/pull-request-panel.test.tsx::browses the change of a request a session works on, one file at a time`,
  `::says that the repository holds no commit of the request, with Start review beside it`,
  `::shows the daemon's reason for a range it cannot tell, not that no commit is held`,
  `::reads no change of a request Ariadne does not work on, and says why`).
- The Terminal setting starts what the user picked and nothing else, with each
  argument whole
  (`ui/src-tauri/src/terminal.rs::tests::automatic_leaves_the_choice_to_the_os`,
  `::every_known_terminal_gets_the_command_as_whole_arguments`,
  `::known_terminals_start_the_way_each_one_takes_a_command`,
  `::a_known_terminal_that_is_gone_is_an_error_and_stays_listed`,
  `::a_custom_command_expands_the_placeholder_into_separate_arguments`,
  `::a_custom_command_is_never_read_by_a_shell`,
  `::a_custom_command_splits_quotes_and_backslashes_by_os`,
  `::refuses_a_custom_command_without_one_program_and_one_placeholder`,
  `::a_custom_program_that_is_not_there_is_named`,
  `::the_choice_survives_a_restart_and_a_broken_file_is_reported`);
  Settings shows and saves it
  (`ui/src/components/terminal-settings.test.tsx::shows nothing in a browser tab`,
  `::saves a known terminal as soon as it is picked`,
  `::saves a custom command on Enter without submitting the form around it`,
  `::shows why a command was refused and keeps what was typed`,
  `::names a saved terminal that is gone`,
  `::selects nothing for a setting it cannot read, so Automatic can be saved`,
  `::looks for installed terminals again each time it opens`).
- The `open_console` command is registered with `id` and `host`
  (`ui/src-tauri/src/console.rs::tests::registers_open_console_with_id_and_host`);
  it refuses an `id` or `host` outside the allowed characters and names the
  argument
  (`::refuses_an_id_or_host_outside_the_allowed_characters`); it accepts the
  session id of a far task
  (`::accepts_the_session_id_of_a_task_on_another_host`); it builds
  `<cli> attach <id>` with `--host <host>` only when set
  (`::builds_attach_with_the_host_only_when_set`); it keeps each argument whole
  on every OS (`::keeps_each_argument_whole_on_every_os`); it picks the
  terminal by OS (`::macos_runs_terminal_app_through_osascript`,
  `::macos_tries_ghostty_first_when_it_opens_command_files`,
  `::macos_keeps_terminal_app_when_another_app_opens_command_files`,
  `::macos_reads_the_app_that_opens_command_files`,
  `::linux_tries_terminal_variable_then_the_fixed_list_in_order`,
  `::linux_skips_a_terminal_that_is_not_installed`,
  `::windows_tries_wt_then_cmd_start`); it returns without waiting for the
  terminal (`::returns_when_the_terminal_starts_without_waiting_for_it`); it
  names the terminals it tried when none starts
  (`::names_every_terminal_it_tried_when_none_starts`); a launched terminal
  receives each argument whole, even from a path with spaces, `&`, `;` and
  `$(` (`::a_launched_terminal_receives_each_argument_whole`); a terminal that
  starts and then fails hands over to the next
  (`::a_terminal_that_starts_but_fails_hands_over_to_the_next`); a failing
  `osascript` returns an error naming Terminal.app
  (`::an_osascript_that_fails_returns_an_error_naming_terminal_app`); the
  Windows plan offers `wt` and `cmd` for a CLI path with a space, `;`, `&`,
  `%` or `^`, each with its arguments apart, and `cmd` starts in the root
  of a CLI at a drive or filesystem root
  (`::windows_runs_a_path_with_cmd_syntax_or_a_semicolon_without_a_shell_string`,
  `::windows_cmd_in_a_root_directory_keeps_the_root`; both prove the plan, not
  a Windows launch, which no test starts);
  a launch starts in its directory (`::a_launch_starts_in_its_directory`); the capabilities file
  gains no permission and the shell no shell plugin
  (`::grants_no_shell_plugin_and_no_new_permission`).
  `release_update` keeps using the shared `installed_cli` in `cli.rs`.
- The Tauri configuration has the restrictive content security policy that
  permits the configurable daemon and Tauri IPC connections without evaluated
  script
  (`ui/src/lib/tauri-config.test.ts::carries a restrictive content security policy`).
- The app-root handler permits only the supported external schemes, opens
  an allowed link directly with no confirmation, leaves an in-app link alone, and does
  neither outside Tauri
  (`ui/src/hooks/use-open-external-links.test.tsx::opens an external link directly, whatever its text says`,
  `::opens a mailto link directly`,
  `::blocks unsafe link schemes before the webview follows them`,
  `::ignores an internal link`, `::leaves a same-origin Tauri fragment link alone`,
  `::leaves a plain browser's link behavior alone`).
- Every pull request reference outside the Forge table (task card, task facts,
  session pull request and panel) is a `PrLink`: a pull request icon and `#number`, the
  real URL as its `href`, the repository and full URL on hover, an accessible
  name carrying the number, repository and task or title, truncation inside its
  container, and a `PR` fallback when no number can be read from the URL
  (`ui/src/components/pr-link.test.tsx::shows a compact number and keeps the full destination`,
  `::falls back to a compact label when the number is unknown`).
- A failed refresh keeps the cached goals on the board under a retryable
  warning that clears after a successful retry, while a read that never loaded
  shows the load error
  (`ui/src/features/goals/goals-list-page.test.tsx::keeps the cached goals under a retryable warning when a refresh fails, and clears it on success`,
  `::shows a load failure, not a refresh warning, when nothing was ever cached`).
- A failed refresh keeps cached tables, goal task lists, and the task panel
  with its history, empty lists included, under the same retryable warning, and
  a successful retry clears it
  (`ui/src/features/tasks/stale-reads.test.tsx::keeps an empty goal task list under the warning, and clears it on a successful retry`,
  `::keeps the cached task and its empty history under warnings, and a retry clears them`,
  `::keeps cached table rows under the warning, and shows a load error with none`).
- The goals screen narrows the board by title and names the search when nothing matches.
- The console shows the plan, the session state, the notices, the
  marks of answered permissions, the title and find, and keeps the view of
  each session (rules 99a to 99i) (`ui/src/features/sessions/trajectory/console-state.test.tsx`).
- The console (rules 89 to 99) draws its regions in order with one scroll,
  draws each turn in the blocks of the terminal console, a turn with no
  segments included, answers a pending permission under its call through
  the guards of 008, rule 48, always shows the attention of a turn, keeps
  the composer of rules 22 to 23c, loads older turns and keeps the place,
  and replaces its state on a reconnect with no item two times, in the
  app's tokens alone
  (`ui/src/features/sessions/trajectory/console-layout.browser.test.tsx`,
  `ui/src/features/sessions/trajectory/trajectory-console.test.tsx`,
  `ui/src/features/sessions/trajectory/store.test.ts`,
  `ui/src/features/sessions/trajectory/tokens.test.ts`).
- A step of the turn console (rules 100 to 109) opens under its row, draws
  its detail by kind, shows raw data only behind `Raw`, copies a section,
  shows images inline and other blocks as linked rows, follows a running
  call, and opens a subagent as a tab with a cancel where permitted
  (`ui/src/features/sessions/trajectory/step-detail.test.tsx`).

- Hosts (rules 51 to 60): `local` maps to the settings base URL and a named
  host is reachable only over HTTP while ready
  (`ui/src/api/hosts.test.tsx::maps local to the settings base URL, whatever endpoint it lists`,
  `::lists a host whose endpoint is not http or https as unreachable, with its error`,
  `::lists a host that is not ready as unreachable, even at an http endpoint`,
  `::calls a ready named host at its endpoint`,
  `::builds a host's stream URL with its filters, and none for an unreachable host`,
  `::reads GET /v1/hosts from the settings daemon, and points api(host) at each host`,
  `::reads a host again at its new address once local's stream comes back`);
  the Hosts screen lists the facts live
  (`ui/src/features/hosts/hosts-page.test.tsx::lists every host with its name, kind, status, endpoint and error, live through host_updated`,
  `::reads a saved pick the daemon no longer lists as All hosts`);
  the host picker shows only with a named host
  (`ui/src/features/hosts/hosts-page.test.tsx::shows no host picker while the daemon lists local alone`,
  `::shows the host picker for a named host that is down`);
  the Hosts table shows the sync state of each named host as a pill,
  and none for `local`
  (`ui/src/features/hosts/hosts-page.test.tsx::shows the sync state of each named host as a pill with the state word alone, and none for local`);
  "Sync now" asks for a full sync, shows progress and a failure's error, and
  is disabled with its reason while the host is not ready
  (`ui/src/features/hosts/hosts-page.test.tsx::asks the daemon for a full sync of a host, and shows progress while the request runs`,
  `::shows the error of a sync request that fails`,
  `::disables Sync now with its reason while the host is not ready`);
  "View logs" opens the logs drawer on the row's host, and the footer opens it
  as before
  (`ui/src/features/system/daemon-logs-drawer.test.tsx::opens with the host of a Hosts row's View logs picked, and from the footer as before`,
  `::opens from the footer, tails the stream, and lets go of it on close`);
  in Chromium and WebKit, every row action stays in view and usable in the
  narrowest window and the narrowest board
  (`ui/src/features/hosts/hosts-page.browser.test.tsx::keeps every row action in view and usable at the narrowest window`,
  `::keeps every row action in view and usable at the narrowest board`);
  each named host has Reconnect in its Hosts row menu, and `local` has
  none
  (`ui/src/features/hosts/hosts-page.test.tsx::reconnects a host from its Hosts row, disabled while it runs, and shows the new status`,
  `::shows the error of a reconnect that fails`,
  `::shows neither Reconnect nor Sync now in the local menu`);
  the Hosts table shows the reach of each host with its reason, and the
  daemon version and uptime
  (`ui/src/features/hosts/hosts-page.test.tsx::shows the reach of a socket-path host and its reason in the words of the picker`,
  `::shows the daemon version and uptime of each reachable host, from its stream's heartbeat`);
  the host picker's drop down picks and keeps a host, shows one state line per host
  with its own icon and colour, the reach, the stream note, the load line and
  held note, opens a failed host's problems at the start, groups them, copies
  a problem, counts the hosts on the trigger, has no management action and
  opens the Hosts page, is reached by the keyboard, and keeps its times
  current
  (`ui/src/features/hosts/host-picker.test.tsx::picks All, local or a named host from its row, and keeps the pick`,
  `::says the state of each host in one line of plain words, with its own icon and colour`,
  `::shows a host with a socket path as not reachable with its reason, never as ready`,
  `::shows the state of a picked named host in the trigger`,
  `::shows the app's stream note in a named host's row while the stream is not connected`,
  `::keeps the load line and the held note of a row`,
  `::opens a failed host's problems at the start, keeps the others closed, and toggles in place without a pick`,
  `::groups the problems in order, shows no empty group, and shows the last in-sync time`,
  `::shows each failure and warning with its item, message, relative time and attempt count`,
  `::copies the item and the full message of a failure and of a warning, and stays open`,
  `::counts the hosts with failures in red on the trigger, or else the hosts with warnings or pending work in amber`,
  `::shows a pending host on the trigger only once it has lasted three seconds`,
  `::starts the three seconds again for a push that follows one that ended first`,
  `::shows a pending host that keeps a failure, or that the app cannot reach, on the trigger at once`,
  `::has no reconnect or other management action, and opens the Hosts page from Manage hosts`,
  `::reaches each row, each open control and each copy control by the keyboard`,
  `::keeps the relative times and the retry countdown current while the drop down is open`);
  in Chromium and WebKit, in the light and the dark theme, the drop down
  stays in a window as narrow as the narrowest board, wraps a long message,
  scrolls a long list with the footer in view, and draws each state line
  legibly
  (`ui/src/features/hosts/host-picker.browser.test.tsx::stays in a window as narrow as the narrowest board, and wraps a long message, in the light theme`,
  `::stays in a window as narrow as the narrowest board, and wraps a long message, in the dark theme`,
  `::scrolls a long list inside the drop down with the footer in view, in the light theme`,
  `::scrolls a long list inside the drop down with the footer in view, in the dark theme`,
  `::draws the words of each state line legibly on the drop down, in the light theme`,
  `::draws the words of each state line legibly on the drop down, in the dark theme`);
  the stream state and heartbeat of each named host
  (`ui/src/events/provider-hosts.test.tsx::keeps each named host's stream state and last heartbeat, and drops them with the stream`);
  one stream per reachable host under its own keys, with the connection
  state `local`'s (`ui/src/events/provider-hosts.test.tsx::opens one stream per reachable host, and none for a host that is down`,
  `::dispatches a named host's event under that host's keys`,
  `::keeps the connection state about local while a named host's stream drops`);
  the dispatcher moves one host's keys
  (`ui/src/events/dispatch.test.ts::patches and invalidates the keys of the host the event came from, and no other`,
  `::refetches only the host whose stream had a gap`,
  `::patches the host's row on host_updated, and reads a host that came up again`,
  `::ignores host_updated from a named host's own stream`);
  a session event patches the sessions lists without refetching them
  (`ui/src/events/dispatch.test.ts::patches a moved session into every cached list and refetches none of them`,
  `::moves a session between status lists and leaves another goal's list alone`,
  `::adds a new session to the lists it belongs in`,
  `::refetches a list whose read is still under way, which a patch would lose to`);
  a task event patches the task lists without reading them
  (`ui/src/events/dispatch.test.ts::starts no read of /v1/tasks for a task_updated when the lists are in the cache`,
  `::takes a task out of the lists whose filter it left, and adds it to the others by id`,
  `::puts task %s on its loaded page, in the daemon's order`,
  `::leaves the pages alone for a task on a page that is not loaded`,
  `::adds the oldest task to the last page when no page is left`,
  `::writes the short row of the task, with no part of the whole one`,
  `::reads again a task list in its %s`,
  `::leaves a read that no screen waits for marked, so the older row does not stay`,
  `::leaves a stale list that no screen shows marked for its next read`);
  `?host=` (`ui/src/routes/paths.test.ts::writes ?host= beside a named host's panel param`,
  `::leaves ?host= out for local, and drops the one a named host's panel left`,
  `::resolves a link without ?host= to local`); `useHostLists`
  (`ui/src/api/host-lists.test.tsx::tags each host's rows with the host, and reports the host that failed on its own`,
  `::keeps the other hosts' rows when one host answers with an error`); the
  board, the panel, the dialog and the attention round trip
  (`ui/src/features/goals/hosts.test.tsx::merges the goals of every host under All, each task row naming its host and no goal line`,
  `::reads only the picked host, and names no host on its goals or tasks`,
  `::opens a goal's panel on the host its link names`,
  `::shows a question a remote host's stream delivers, and answers it on that host`,
  `ui/src/features/new/new-dialog-hosts.test.tsx::opens a goal on the host pick, and reads that host only`,
  `::opens on local under All`).

- The screens that write `local` say so and show no host sync
  (`ui/src/components/local-note.test.tsx::says it shows and writes local, and shows no sync of the named hosts`);
  the AI tab
  shows and writes each host's device
  (`::shows each host's own device and writes a device change to that host alone`);
  the repositories table shows a pill for each host with a checkout, with none,
  with no forge to match by, or not known yet
  (`ui/src/features/repositories/repositories-page.test.tsx::says which hosts hold a checkout of each repository and which lack one`,
  `::marks each repository of a host that never synced as not known yet, with a dash`,
  `::says a repository with no forge has none to match a checkout by, not that it has no checkout`).
- The agents screen groups an agent under one tab over every selected host
  and writes to `local`
  (`ui/src/features/agents/agents-hosts.test.tsx::makes one tab and one row of an agent and a model two hosts share, with no switcher chips`,
  `::writes a switch to local, whichever host the row came from`,
  `::says which host's agents failed to load beside the agents of the host that answered, with a retry`,
  `::names the failed host beside a host that answered with no agents`,
  `::names every host whose agents failed, each with a retry, when none answered`).
- A host the app cannot reach is named, with its reason, in each dialog, card
  and error state (rule 75): the default and the disabled row of the New dialog
  (`ui/src/features/new/new-dialog-hosts.test.tsx::opens a %s on local where the picked host cannot be reached`,
  `::lists an unreachable host for a goal as a disabled row with its reason`);
  the AI tab (`ui/src/features/unreachable-hosts.test.tsx::shows the reason of an unreachable host on the AI tab, with no skeleton`);
  an error of a named host and the hint for `local` alone
  (`::shows an error state, with the host's reason and no URL hint, when a named host's goals fail`,
  `::shows the daemon hint only for local, on a table of a named host`);
  a warning for some hosts and an error state for all
  (`::warns, not errors, when only one of two hosts fails to list sessions`,
  `::shows an error state for each host when every host fails to list sessions`);
  the Agent filter (`::lists the agents of each selected host in the sessions Agent filter`).
- The Forge tabs merge hosts, open a panel on the row's host, offer the hosts of
  a repository for a review, and name the host of each issue
  (`ui/src/features/forge/forge-hosts.test.tsx::merges the pull requests of every host under All, and opens a panel on its row's host`,
  `::narrows to one repository by its forge name on every host, and skips a host without it`,
  `::offers the hosts where the repository is registered for Start review, the row's host first`,
  `::merges the issues of every host, and names the host of each`).
- The logs drawer opens the log of the picked host and of the host its select
  names (`ui/src/features/system/daemon-logs-drawer.test.tsx::opens the log of the picked host, and of local under All, and follows the drawer's own host select`,
  `::defaults to local under All hosts`,
  `::shows no host select while the daemon lists local alone`,
  `::lists a host it cannot reach as a disabled option with its reason, and defaults to local over such a pick`,
  `::keeps the host it opened on when that host goes down, and says why`).
- The dashboards screen has no host select and queries the picked host
  (`crates/ariadne-daemon/tests/it/host_queries.rs::the_shipped_dashboard_totals_work_and_keeps_daemon_resources_per_host`,
  `ui/src/routes/dashboards.test.tsx::shows no host select of its own, and queries the host of each host pick`,
  `::opens no iframe before the hosts answer, then opens on the picked host`,
  `::drops the unreachable reason when the iframe leaves the screen`,
  `::stays on All when the picked host leaves the list and returns unreachable`,
  `::opens on All when the picked host drops before the iframe opens`,
  `::opens no iframe when the hosts cannot be read, and opens it once a retry reads them`,
  `::opens on All over a host pick it cannot reach`,
  `::sends no stale host when the saved pick is no longer listed`,
  `::keeps the picked host when it drops and returns, says why, and neither switches the iframe nor reloads it`); the iframe's datasources point at
  `/v1/hosts/{host}/` (`ui/dashboard/src/datasource-api.test.ts::points both datasources at the named host, or at all of them`,
  `ui/dashboard/src/page-params.test.ts::reads the daemon, the dashboard and the theme off the query string`).
- The New dialog on Goal follows rule 79
  (`ui/src/features/new/new-dialog-hosts.test.tsx::clears the model and the effort when the host changes, in each agent row`,
  `::keeps the picked repository of a goal when the host changes, and creates on that host's checkout`,
  `::refuses a goal on a host with %s in place of the picked one, and keeps the pick`,
  `::starts the workflow of a goal again when the host changes from the saved one`,
  `::keeps and names a saved repository that the new host lacks, and creates nothing until it is removed`,
  `::matches a repository with no forge to none on another host, and names its path`,
  `::matches one checkout to one of two picks made on different hosts, and names the other`,
  `ui/src/features/repositories/pairing.test.ts::leaves a checkout to the repository of the pick's host that is on its branch, picked or not`,
  `ui/src/features/new/new-dialog-hosts.test.tsx::names a picked host that goes down or away, and creates nothing on another one`,
  `::keeps the create disabled while the hosts load, and shows no host`,
  `::creates on a picked host whose sync failed, with no warning`,
  `::names the host of a goal created on a named host, and offers all hosts when the pick leaves it out`).


Stepper acceptance for rule 22f:
- Body typography, no question text, short title, recommendation, progress, companion grouping and pick advancement:
  `ui/src/features/sessions/console/form-stepper.test.tsx::groups Claude companions and advances a single pick before sending multiple picks`.
- Custom answers and Skip omit unselected content:
  `ui/src/features/sessions/console/form-stepper.test.tsx::sends only custom text and skips without content`.
- No message in the bar for one question, and immediate submission:
  `ui/src/features/sessions/console/form-stepper.test.tsx::leaves the message to the transcript for one question and sends its choice immediately`.
- Keyboard focus, arrows, numbered Other row and Back:
  `ui/src/features/sessions/console/form-stepper.test.tsx::moves between rows and returns to the previous question`.
- Composer keys stay outside the card shortcuts:
  `ui/src/features/sessions/console/form-card.test.tsx::keeps composer number and Enter keys outside the question shortcuts`.
- Dismissed bars open read-only:
  `ui/src/features/sessions/console/form-stepper.test.tsx::keeps a dismissed card to one status and opens its full form read-only`.
- Number validation and submission:
  `ui/src/features/sessions/console/form-stepper.test.tsx::validates a number step and keeps shortcuts inside the card`.
- Summary expansion and marked read-only picks:
  `ui/src/features/sessions/console/form-stepper.test.tsx::opens an answered summary read-only with its picks marked`.
- Attention-strip companions and recommendation:
  `ui/src/features/goals/attention-forms.test.tsx::answers one Claude question with its companion and Recommended badge in place`.
- Antigravity `qN` and `qN_other` fields:
  `ui/src/features/sessions/console/form-stepper.test.tsx::shows a choice and its _other field as one step and sends the typed text under its key`,
  `::shows the _other text of a closed form in the line of its question`,
  `ui/src/features/sessions/trajectory/question-message.test.tsx::draws an untitled _other field of an expanded form in its choice question`,
  `ui/src/features/goals/attention-forms.test.tsx::answers one question with an _other companion with one click`.

The desktop follows spec 040 rule 59 for step placement.
`ui/src/features/sessions/trajectory/run-order.test.ts` proves that an unread
older run retains a late tool while the newest run receives a new tool.
- Rule 136: `ui/src/features/sessions/trajectory/session-settings.test.tsx::lists the mode and each option with its value, and posts the picked one`,
  `::goes back from the values of an option to the whole menu`,
  `::opens nothing with Ctrl+G where the session has no mode and no option`,
  `::opens with Ctrl+G and picks a mode by keyboard`,
  `::shows a choice as pending until the agent confirms it` and
  `::shows why a choice was refused beside the value that stays`.

Acceptance for rule 137:
- The methods, the agent request and the retry:
  `ui/src/features/sessions/console/login-card.test.tsx::shows the login methods of the agent`,
  `::sends the login request for the picked agent method`,
  `::sends a null method on retry`.
- A terminal method shows its command and the host, copies it and runs nothing:
  `ui/src/features/sessions/console/login-card.test.tsx::shows the command and the host of a terminal method, copies it, and runs nothing`,
  `::names the host of a session opened on a named host, which its daemon calls local`.
- A failed login and a refused request keep the methods:
  `ui/src/features/sessions/console/login-card.test.tsx::shows the reason of a failed login and keeps the methods`,
  `::shows why the daemon refused a login request and keeps the methods`,
  `::shows no reason of a login that is resolved`.
- The card closes with no login:
  `ui/src/features/sessions/console/login-card.test.tsx::closes when the session state has no login`.
- The blocked banner:
  `ui/src/features/sessions/session-blocked-banner.test.tsx::points a login wait at the methods, not at a question`,
  `ui/src/features/sessions/session-detail-view.test.tsx::says a session that waits for a login needs a login`,
  `::says on the activity tab that a session waits for a login`.
- The attention list:
  `ui/src/features/goals/attention-permissions.test.tsx::lists a session that waits for a login, with a link to its console`.

- Rule 150: `ui/src/features/pull-requests/pull-requests-page.test.tsx::heads the table with one row of headings, none over another`,
  `::shows the checks %s as a pill in the CI column`,
  `::shows the forge approval over the Ariadne review, each a pill after its word`,
  `::shows the forge decision %s as a pill on the Forge row`,
  `::shows the review result %s, asked %s, as a pill on the Ariadne row`,
  `::names the fact and the value of a pill in its hint`,
  `::links the review session in the second row while Ariadne reviews`,
  `::links the keeper session in the first row while Ariadne babysits`,
  `::links in the first row only the session of the task that opened the request`,
  `::draws each session as a pill, apart from the colours of the values`,
  `::opens the request's panel from a click on the space of a work cell, and its session from the link`,
  `ui/src/features/pull-requests/hosts.test.tsx::draws each work pill in the colour of the host of its session`,
  `ui/src/features/forge/forge-hosts.test.tsx::links the task session of each host that has one, each on its host`,
  `::names the host of each session link by its dot, its hint and its name`,
  `ui/src/features/forge/forge-tables.browser.test.tsx::lays the heading in one row, and aligns the words and the pills down each column`,
  `::fits the wide request columns in 960 pixels, with a long login and a long host name`,
  `::folds each request row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`,
  `::folds each request row at the narrowest Forge width, in the dark theme, with nothing scrolled or cut`,
  `::keeps CI, Approval and one review side by side at the narrowest Forge width`,
  `::wraps the sessions of a request that both hosts work on, with nothing scrolled or cut`.

## Known gap

The goal panel, the session panel, the session detail view, the sessions
screen, the task card, the goal actions and the attention list
(`goal-panel.tsx`, `session-panel.tsx`, `session-detail-view.tsx`,
`sessions-page.tsx`, `task-card.tsx`, `goal-actions.tsx`, `attention.ts`)
have no `*.test.tsx`
or `*.test.ts` of their own: what they draw is exercised only incidentally,
through `detail-panels.test.tsx`, `pane-focus.test.tsx` and
`goal-board.test.tsx` mounting the screens that hold them. Rule 19's
account of the sessions screen in particular rests on reading
`sessions-page.tsx` rather than on a test asserting it, apart from the host
behaviour of rule 61.

The tests of `npm test` run in jsdom and measure no layout. The scroll
rules (89 to 89e, 96 to 96j, 99f and 99h) and the layout parts of rules 120,
121 and 125 to 127 are out of this gap: `npm run test:browser`
proves them with real layout in Chromium and WebKit. No test measures the
drop of a status fact in a browser (rule 99b): the jsdom tests give the
widths, and the browser test of rule 89 only shows that both rows stay whole
and in order from 560 to 240 CSS pixels.

The jsdom test of rule 39 reads the classes that set the floor and the hide
widths, not the drawn widths. The browser test proves the fit at 33.9rem, but
no test proves the width at which each column hides.

## Sources

`ui/AGENTS.md` (the layout and the conventions), `ui/src/`, `ui/src-tauri/`,
037 (`GET /v1/hosts` and `host_updated`),
`ui/dashboard/`, `ui/src/test/flaky.ts`,
`ui/dashboard/src/test/flaky.ts` (the explicit bounded test marker).

Interaction reference: [Introducing Devin](https://docs.devin.ai/get-started/devin-intro),
for conversation beside selected activity details. Ariadne retains its own components and themes.

The console follows the layout and the blocks of the terminal console (008,
rules 41 to 57) in React, with no embedded terminal: one layout with one
scroll, a permission picker under its call, and a question's form in its
message (rules 89 to 94a). Native text selection and links that open in the
browser stay, and so do Find, Expand, the plus menu, Stop and the Retry of a
failed send.

### Loaded transcript find

The console offers Find in transcript and a scoped Ctrl/Cmd+F shortcut.
The control is an icon button with the accessible name "Find in transcript", in the header row of the console beside the title. No row holds only the find control.
Ctrl/Cmd+F opens the find pane below the header row.
Text fields, editors, the composer, and nested dialogs retain keyboard ownership.
Search uses the current view's loaded block text, including folded activity and tool details.
Each occurrence has a count and an active mark in a separate result pane. A final answer indexed as a message is counted once.
Previous and Next controls select occurrences. Enter and Shift+Enter in the search field also select occurrences.
The pane opens the matching block and scrolls to its marked row through the retained reading place.
Pending requests and drafts stay intact.
Escape closes find and restores focus. Stream updates retain the selected block and occurrence offset while available.
The coverage message identifies unloaded history. Load earlier history uses the existing page action.

Acceptance: `ui/src/features/sessions/console/transcript-find.test.tsx` proves result navigation, history selection stability, focus return, and shortcut ownership.
`ui/src/features/sessions/trajectory/console-state.test.tsx::counts a displayed final answer once` proves the final answer count.
`ui/src/features/sessions/trajectory/console-state.test.tsx::puts the find icon in the header row and opens the find pane below it` proves the place of the control and the pane.

### Session panel facts and console name

99e1. The session panel always shows its facts (rule 151). A saved setting that the app no longer has is dropped when the settings load.
`Step`, `Model` and `Tokens` come from the session state of the trajectory, else from the session row, and the tokens follow a `session_patch`. A session state read for another session is not used.
`Model` is one fact in the form of the goal's `Orchestrator`: `<agent>:<model> @ <effort>`, with no `@` where no effort is set.
The heading shows the icon of the panel's own host by rule 74, and the console shows the mode.
The model, the effort and the tokens show in the status rows of the console too (rule 99b): the facts say what the session is, and the rows what its console does now. The context and the cost of the agent show in the console alone.
The subtitle of the console is the title the agent gives, and never the heading of the panel (rule 99e).

Acceptance:
`ui/src/features/sessions/session-detail-view.test.tsx::always shows the facts, whatever an earlier release saved` and `ui/src/stores/settings.test.ts::drops a saved setting the app no longer has, and keeps the settings beside it` prove that the facts always show and that an old saved value causes no error.
`ui/src/features/sessions/session-detail-view.test.tsx::shows the agent, the model and the effort of the trajectory as one fact` proves the `Model` fact, `::shows no live fact of the session the panel left` proves the session scope, and `::follows the tokens of the trajectory in the facts` proves the live tokens.
`::names the host of the panel in the heading, whatever the snapshot says` and `::names no host in the heading with only local listed` prove the host icon.
`::keeps the context and the cost of the turn in the console row alone` proves what the console alone shows.
`ui/src/features/sessions/trajectory/console-state.test.tsx::shows no subtitle when the agent gives no title, so the console never repeats the panel title` proves the subtitle.
