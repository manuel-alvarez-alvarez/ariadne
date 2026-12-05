# The watchdog

The watchdog is one agent session on a daemon that watches the work of that
daemon. The daemon detects each problem and records it as an incident. The
watchdog reads the incident, acts inside fixed limits, or gives it to you.

Turn it on when you run tasks that nobody watches. With it off, Ariadne acts as
it did before the watchdog existed (see [With the switch off](#with-the-switch-off)).

The rules are in [the watchdog specification](../specs/042-watchdog.md).

## Turn it on

Each daemon keeps its own setting. A host's setting is not copied to another
host. Select a model first: the switch refuses to turn on without one.

```sh
ariadne models ls
ariadne watchdog set --model claude-acp:claude-opus-5 --effort high
ariadne watchdog set --on
ariadne watchdog show
```

The first command lists the models you can pick. A model is written
`AGENT:MODEL`. You can also give the model and the switch in one command:
`ariadne watchdog set --on --model AGENT:MODEL`.

| Setting | Default | Change it when |
| --- | --- | --- |
| `--on` / `--off` | off | You want the watchdog to watch this daemon. |
| `--model AGENT:MODEL` | none | Required before `--on`. Pick a model that you trust with small decisions. |
| `--effort EFFORT` | the automatic effort of the model | The model lists the effort. A change of model or effort moves the live session between turns. |
| `--held-wait-secs SECS` | 600 | A task may wait this long on a held host before the watchdog hears of it (`task_held_wait`). From 60 to 86400. |

`ariadne watchdog set` sends only the flags you give. A setting that you
leave out stays as it is.

The daemon refuses a setting and writes nothing in these cases:

| Code | Meaning |
| --- | --- |
| `watchdog_model_required` | You turned it on with no model. |
| `watchdog_model_unknown` | The catalog of this daemon does not list the model. |
| `watchdog_model_disabled` | The model is off in the catalog. |
| `watchdog_agent_unsupported` | The agent has no launch restriction. Use `claude-acp`, `codex-acp`, `opencode` or `opencode-v2`. |
| `watchdog_effort_invalid` | The model does not list the effort. |
| `watchdog_held_wait_invalid` | The held wait is below 60 or above 86400 seconds. |

The watchdog runs in `<home>/watchdog`, with no repository. The daemon starts
its one session when you turn it on and when the daemon starts. The `state` in
`ariadne watchdog show` is one of:

| State | Meaning |
| --- | --- |
| `off` | The switch is off. |
| `starting` | The session is starting. |
| `running` | The session runs. |
| `exhausted` | The model has no quota left and no other model could take over. |
| `given_up` | The session could not start, or stalled after every relaunch. |

Turn the watchdog on for another host with `--host NAME`:
`ariadne watchdog set --host builder --on`. `--host all` is refused for a
write. The Watchdog page of the desktop app has the same switch, model,
effort and held wait, with a host picker.

## Talk to the watchdog

Open its console with `ariadne watchdog attach`. It is a session like any
other, so you type to it and read its turns. With no session, the command fails
and names the `state`. The desktop app opens the same console from the Watchdog
page.

No agent can send text to the watchdog. Its only inputs are the daemon and you.
Use the console to ask why it did something, or to tell it how you want a kind
of problem handled. For something to remember across sessions, write the notes.

## Read what it saw and did

### Incidents

```sh
ariadne watchdog incidents
ariadne watchdog incidents --all --kind task_failed
ariadne watchdog incident INCIDENT_ID
```

The list shows each incident that is not closed, newest first, with `id`,
`kind`, `subject`, `count`, `state`, `disposition` and `age`. `--all` adds the
closed rows. `--state` and `--kind` narrow the list. `ariadne watchdog incident`
prints one incident with its evidence and each action that the watchdog took on
it. The daemon deletes a closed incident 30 days after it closed.

A repeat of one problem folds into one row and raises `count`. The watchdog is
not told again.

The `state` of an incident:

| State | Meaning |
| --- | --- |
| `open` | The watchdog has not been told. |
| `told` | A prompt carried it to the watchdog. |
| `with_user` | It is for you. An item stands in your attention list. |
| `closed` | The cause ended, or the switch went off, or the location is muted. |

The `disposition` is the one decision on a row: `handled`, `dismissed`,
`raised` (given to you), `answered` or `backstop` (the time limit ran out). The
first decision is final. A decision does not close a row. A handled incident
stays open until its cause ends, so a repeat does not wake the watchdog again.

The kinds are task failures and launch failures, quiet, exhausted, errored or
disconnected sessions, questions, permission requests, failed forge fetches,
and the typed kinds: `host_down`, `host_sync_failed`, `far_host_unreachable`,
`forge_rate_limited`, `webhook_refused`, `hook_reconcile_error`, `tunnel_down`,
`api_internal_error`, `background_loop_failed`, `relay_failed` and
`task_held_wait`. A `log` row
stands for a `warn` or `error` line of the daemon log that no typed kind
covers. It names the code location of the line. The daemon tells the watchdog
of one location once in one hour at most.

### Notes

```sh
ariadne watchdog notes
ariadne watchdog notes set --file notes.md
```

The notes are one document of 32 KiB at most. Both you and the watchdog can
write them. The first prompt of each new watchdog session carries the notes,
and the daemon renews the session when its context is 70 % full, so the notes
are its memory. When you edit them, the watchdog hears of it once, in its next
prompt. The watchdog may write its notes 30 times in one hour.

### Mutes

```sh
ariadne watchdog mutes
ariadne watchdog unmute MUTE_ID
```

A mute silences one log location. The watchdog adds a mute when a log line
repeats and needs no action (10 mutes in one hour at most). A muted location
records no incident, and its open row closes with the reason `muted`. A mute
lasts until you clear it with `ariadne watchdog unmute`. Only you can clear a
mute.

## What the watchdog does alone

For each incident, the watchdog can:

- read a task or a session, and read the incidents and the notes;
- send text to a session of any seat but its own, as a prompt that waits behind
  a running turn;
- relaunch a session, or switch it to another model;
- fail, retry or cancel a task;
- move a task to another host (see [Tasks on held and down hosts](#tasks-on-held-and-down-hosts));
- answer a question of an agent when the task, the goal, the rules of the
  repository or an earlier answer of yours settle it, and route each other
  question to the orchestrator or to you;
- allow or deny a permission request that the AI permission model scored
  between its two thresholds, or give it to you;
- send text to the orchestrator of the source goal, for a task that runs on a
  worker host;
- resolve an incident as handled or dismissed, mute a log location, and write
  the notes.

It acts only on its own daemon. A task or a session on another host is refused,
and the refusal names the host whose watchdog can act on it.

### Tasks on held and down hosts

A host over its load limits is held: it starts no new task (see
[Hosts](hosts.md)). A task that waits on a held host for longer than the held
wait (600 seconds by default) is a `task_held_wait` incident. The incident
closes when the task starts, moves or ends. A `host_down` incident lists the
tasks of the down host in its evidence.

The watchdog moves each such task with `move_task` and no host, so the daemon
places it on the best other host. It moves only a `pending`, `ready` or
`failed` task with no running agent.

- When the move waits for the old host to answer (`move_pending`), the
  incident stays open. The move ends by itself when the host answers. It
  uses up the `move_task` count while it waits, and frees it only if it
  ends without moving the task.
- When the daemon refuses the move, the task stays, and the watchdog gives
  you the incident with the reason. For example, no other host is eligible,
  or a copy that can start sits on a host that does not answer.

Only the daemon that sent a task to a worker moves it. The watchdog of a
worker does not move a task of another daemon.

### Hard limits

The daemon counts the calls that finished (`done`) and refuses a call that the
limit leaves no room for, with the code `watchdog_limit`. A call that failed
or was refused does not use up a count, but the daemon records it. A count of a session or a task starts again when the subject
makes progress (the agent is heard from, or another actor moves the task).

| Action | Limit |
| --- | --- |
| `send_to_session`, `relaunch_session`, `switch_session` | 3 for each session since its last progress |
| `fail_task`, `retry_task`, `cancel_task`, `move_task` | 1 each for each task since its last progress |
| `raise_user_item` | 1 for each subject |
| `resolve_incident`, `answer_question`, `answer_permission` | 1 each for each incident, and never counted again |
| `route_question` | 2 for each incident |
| `send_to_source` | 3 for each task |
| `write_notes` | 30 in one hour |
| `mute_location` | 10 in one hour |

Other limits:

- The watchdog session can read only under the Ariadne home, a registered
  repository or a worktree. It cannot run a command, write a file or reach the
  web. The daemon launches the agent with those restrictions, and ends the
  watchdog if a client runs a command that it did not ask about.
- The watchdog cannot change its own setting, and it cannot clear a mute.
- A confident deny of the AI permission model stays final. The watchdog sees
  only the requests between the thresholds.
- A question of an orchestrator that is still planning goes to you at once.

### What stays with you

- The switch, the model and the effort.
- Each incident that the watchdog does not settle in time. The daemon is the
  backstop: when the deadline of an incident passes with no decision, it goes to
  you. The deadline is 10 minutes, and 2 minutes for a permission request.
  Most incidents become one attention item. A question, a permission request
  and a session error raise no new item: the item of today stands for them. A
  permission request goes to the console as a question, and the other two
  reach you as the item that the daemon raised before the watchdog existed.
  This holds while the switch is on, also when the
  watchdog session is down. With the switch off, the daemon records no
  incident, so no backstop runs.
- A question that the watchdog raised, a permission request that it gave back,
  and each item that it raised. Read them with `ariadne attention`.
- A watchdog that stopped. The items `watchdog:session` (the session cannot
  start, or the model is exhausted) and `watchdog:switched:SESSION` (the daemon
  moved the watchdog to another model) ask you to look. Resume from the console,
  or turn the switch off and on, to clear a give-up.
- A failure of the incident code. The item `watchdog:incident_code` shows the
  last error. The watchdog never records an incident about itself.

## With the switch off

With the switch off, the daemon records no incident and runs no watchdog
session. Each rule that the watchdog replaces acts as it did before:

- the daemon nudges, flags and relaunches a quiet session itself, and fails a
  task whose agent wedges after every relaunch, and tells the orchestrator of a
  failed or quiet task;
- a question and each permission request reach you at once, as an attention
  item and in the console;
- a spent launch budget fails the task.

The incidents, notes and mutes you stored stay readable. When you turn the
switch off, each open incident closes with the reason `switched_off`, and a
question or a request that waited on the watchdog goes to you at once.

## Check it

`ariadne doctor` has a `watchdog` section. It is `ok` with "off", or with
"running" and the model. It warns, and never fails the report, when:

- the watchdog is on with no model, with a model that the catalog no longer
  lists, or with a model that is off;
- the state is `given_up`: the session cannot start. Run `ariadne watchdog
  attach` to see why;
- the state is `exhausted`;
- the item `watchdog:incident_code` stands.

Each warning names the command to fix it.
