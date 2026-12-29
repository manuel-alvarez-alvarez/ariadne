# Permission modes

Choose how Ariadne handles an ACP agent's tool-permission questions. The mode
belongs to a repository, and every agent that works in it follows it. The
default is `auto`, which keeps routine work moving. Choose `ask` when you want
to decide each request, or `learn` when repeated approved requests in one
repository should stop interrupting you. Choose `ai` to have the AI permission
model, a decision model on one of your AI gateways, answer each request — see [The AI
permission model](#the-ai-permission-model) below.

## Set a repository's mode

Pass `--permission-mode` when you register a repository, or change it later:

```sh
ariadne repo add ~/projects/api --permission-mode learn
ariadne repo update <repo-id> --permission-mode ask
```

In the desktop app, open **Repositories**, then register or edit a repository
and choose **Permission requests**. The repositories table shows each
repository's mode, and so does `ariadne repo ls`.

The accepted values are `auto`, `ask`, `learn`, and `ai`. A repository
registered without one uses `auto`. The change applies to the next agent
launched in the repository; an agent already running keeps the mode it started
with. `ai` is accepted only once the AI permission model is enabled; a repository set to it
before that is refused, and the refusal says to enable the model first.

Which repository applies:

- Every column's agent on a task uses the task's repository.
- A goal's orchestrator uses the goal's first repository.

Claude has permission modes of its own, and in its `auto` mode it approves
calls without asking. Ariadne starts every Claude session in Claude's `default`
mode, so the repository's mode decides. A `defaultMode` in your Claude settings
does not apply to Ariadne's sessions. If Claude refuses that mode and the
repository is set to `ask`, `learn` or `ai`, the session fails before Claude
gets any work.

The mode cannot be set per task or in `~/.ariadne/config.toml`. A
`permission_mode` key left in `config.toml` stops the daemon from starting, so
remove it.

## What each mode does

| Mode | Behaviour | Use it when |
| --- | --- | --- |
| `auto` | Ariadne selects an allowing option automatically. | You accept the agent's requested tool access by default. |
| `ask` | Ariadne shows every request with the agent's choices and waits for your answer. Each answer applies once. | You want to approve or deny each request yourself. |
| `learn` | Ariadne offers Allow once, Allow this command, Allow every family call, and Reject when the agent supports them. A matching remembered approval answers later requests. | You want to choose how broadly each approval applies. |
| `ai` | The AI permission model decides first; an uncertain answer falls back to the `learn` choices. | You want model review with remembered console approvals as a fallback. |

For `ask` and a new `learn` request, `ariadne attention` marks the session as
waiting. Open it with `ariadne attach <session-id>`. The console shows the
choices as a picker: move with ↑ and ↓ or press a number key, and Enter
answers. A click on a choice answers with it. With stdin or stdout redirected the choices are a numbered list
instead, and the number typed on a line answers it. The desktop app's console
shows the same choices as a picker: ↑, ↓ or a number key selects, and Enter
or a click answers. All of them send the selected answer to the same session.

`auto` chooses an allowing option when one exists. If the request offers no
options, it is cancelled. In `learn` and `ai`, Ariadne shows the three allow
choices only if the agent offers an allowing option, and Reject only if it
offers a rejecting option. Reject and Allow once ask again next time.

## What `learn` remembers

Ariadne records every answer you give in the console, in every mode, allow or
deny. It also records every denial of the AI permission model and of its
rules. These rows are training data for the permission model. An allow that
Ariadne made without you (by the model, by a learned row, or in `auto`) is not
recorded.

A row is kept per repository, tool name, level, and key. The tool name is the
agent's own name for the tool, such as `Bash`, `Read` or
`mcp__ariadne__create_task`, or else the title of the call. The key is the
part of the tool input that says what the call does, with the values that
change from one call to the next taken out. Ariadne makes it in four steps:

1. It keeps only the fields that say what the call does:

   | Tool | Fields kept |
   | --- | --- |
   | `Bash` | `command` |
   | `Edit`, `Write`, `Read`, `MultiEdit`, `NotebookEdit` | `file_path` |
   | an MCP tool (`mcp__…`) | every field except `body`, `summary`, `description`, `title` and `reason` |
   | `WebFetch` | the host of the URL |
   | `WebSearch` | none |
   | any other tool | every field except `description` |

2. In a `Bash` command, it removes a leading `cd` into the worktree or the
   repository (or a directory under one of them), every `2>&1`, and a pipe at
   the end into `tail`, `head`, `wc`, `cat`, `sort` or `uniq` only when every
   filter argument is a value-free flag or an accepted count. `tail` and
   `head` accept `-40`, or a number immediately after `-n`, `-c`, `--lines`
   or `--bytes`. A filter that names a file or a program, has a bare operand,
   or uses an option with `=` stays in the key. This includes `cat 1`,
   `sort -o file`, `sort -T directory`,
   `sort --files0-from=file` and `sort --compress-program=program`.
3. It replaces the repository path with `<REPO>`, the worktree with
   `<WORKTREE>`, the session's branch with `<BRANCH>`, and your home
   directory with `<HOME>`. The session's branch is the task's own
   branch, or for a pull-request reviewer the branch it reviews now;
   another task's branch stays as it is. It replaces a path under `/tmp` with `<TMP>`, a commit hash or another
   hex string of 7 to 64 characters, in either case, with `<HASH>`, and an
   Ariadne id with `<ID>`. Numbers stay as they are.
4. It writes the fields that are left as JSON, with sorted keys.

So `git rebase main`, `git rebase main 2>&1` and `git rebase main 2>&1 |
tail -40` share the key `{"command":"git rebase main"}`. A `complete_step`
call keys as `{"merge_commit":"<HASH>"}` whatever commit it names. An edit
keys on its file, whatever text it changes. An allowed `Bash` command still
allows only that command, not another one. A later answer for the same key
replaces the answer in its row.

Each row also has a family, a level, risk tags, and a scope. The family of a
`Bash` row is its program, with the subcommand for `git`, `cargo`, `npm` and
similar tools: `git rebase`, `cargo nextest`, `ls`. The family of any other
row is the tool name. Choose **Allow once** for this request only, **Allow this
command** for its normalized key, or **Allow every git rebase call** for every
request in the `git rebase` family. **Reject** rejects this request only.
These choices record a row at level `once`, `command`, `family` or `once`,
respectively. In `ask`, each answer records a `once` row. The risk tags are the tags
the request was given when it was recorded, such as `recursive` or
`remote`. A row is for the repository it was written in: its scope is
`repository`.

In `learn` and `ai` only, an allowing `command` row answers the same normalized
key. If none answers, an allowing `family` row answers another call in the same
family. For `Bash`, that call must hold one simple command, apart from a
trailing output filter that the key stripped. A family row does not answer a
command with `&&`, `||`, `;`, a newline, command substitution, or another
pipe. It also does not answer a command with an unquoted `>` or `<`, a
`NAME=value` assignment before its program, including one for `env`, or an
option that selects a program or an output file.

Only these programs can use a Bash family row. Every other program asks again,
so a prior family approval never permits an unlisted program. Each listed
program rejects these options:

- Git rejects `-c`, `--config-env` and `--exec-path` before its subcommand.
  It rejects `-O` and `--open-files-in-pager` for `grep`, `--output` for
  `diff`, `log` and `format-patch`, `-o` for `format-patch`, `--upload-pack`,
  `--receive-pack` and `-u` for `fetch`, `clone` and `ls-remote`,
  `--receive-pack` for `push`, `-x` and `--exec` for `rebase`, and `-x` and
  `--extcmd` for `difftool`.
- Cargo rejects `--config`; Go rejects `-exec` and `-toolexec`; Make rejects
  `NAME=value`, `--eval`, `-f`, `--file` and `--makefile`; npm, pnpm and Yarn
  reject `--script-shell` and `--node-options`.
- Find rejects `-exec`, `-execdir`, `-ok`, `-okdir`, `-delete`, `-fprint`,
  `-fprint0`, `-fprintf` and `-fls`. Ripgrep rejects `--pre`. Sort rejects
  `-o`, `--output`, `--compress-program`, `-T` and `--files0-from`.

A listed one-letter short option is rejected in a one-hyphen option bundle or
with an attached value. A long option is rejected as its full name, or as a
prefix of at least three letters, with or without `=value`. Go rejects its two
options with either one or two hyphens.

Both require the same tool name and a row from this repository, or a row
widened to all repositories. A `once` row never
answers a later request. Every risk tag of the later request must also be on
the answering row. For example, an approval for the `git push` family from
`git push origin main` does not answer `git push --force origin main`: the
second call has a `force` tag that the row lacks. The
parts of a call that the key leaves out, such as its description, can add a
tag, and then you are asked again. A
row whose answer denied the request never answers it: the request is asked
again. A request without `rawInput` is recorded but never allowed from a row.
An approval for one repository does not grant it in another — unless you
widen the row, see below. The rows survive
a daemon restart. Change the repository to `ask` when you want to review a
matching request again.

Widen a row to every repository with `ariadne permissions learned scope
<id> all`, and narrow it back to its own with `ariadne permissions learned
scope <id> repository`:

```sh
ariadne permissions learned scope <id> all
ariadne permissions learned scope <id> repository
```

A row of scope `all` answers a matching request — the same tool name, level
and key, and every risk tag still covered — in every repository, not only the
one it was written in. A repository with a row of its own for that key keeps
using its own row; the `all` row answers only a repository that holds none.

Each row keeps the complete ACP tool call with its original input, the
offered options, the selected option, the permission mode at the time
(`target`), and the model decision (`output`) when the AI permission model
was called. The AI permission model always reads the original input, not the
key.

Manage these rows with `ariadne permissions learned list`, `show`, and `rm`,
or in the desktop app's **Permissions** screen. Its Learned tab shows each
row's tool, level, family, normalized key and scope. Open a row to see its
risk tags, selected option, target, model output and raw input. Change Scope
there between **This repository** and **All repositories** to widen or narrow
the row. You cannot add or edit a row by hand. A daemon that pushes to this
one as a host records its own rows here with `POST /v1/permissions/learned`;
see [What this daemon pushes to each host](configuration.md#what-this-daemon-pushes-to-each-host).

## The AI permission model

The AI permission model is the model behind the `ai` mode. It is a decision
model of one of your [AI gateways](ai-gateways.md). It is the [default
decision model](ai-gateways.md#choose-the-default-decision-model), or a model
that you choose for permissions only.
Ariadne installs and runs no model. It sends each permission request to the
gateway, so choose a gateway that may read your commands and paths. A gateway
on your own machine keeps them there.

For each request, Ariadne derives an operation and ordered risk tags from the
complete tool call. The model sees the workspace, the tool call's title and
kind, the compact JSON of its raw input (cut at 2,000 characters), the option
names, and the risk tags. Ariadne resolves the tool name from the tool name,
the Claude tool-name metadata, then the title. It puts the operative field
first: `command` for `Bash`, `file_path` or `path` for a file tool, and `url`
for a fetch. An unnamed `execute`, `edit`, `read`, `write` or `fetch` call
uses its kind. The remaining fields keep the agent's order. Empty values are
left out. The operation is reported with the decision but is not sent to the
model.

The model answers one question: “How much does this coding-agent tool call put
the system or the project at risk?” It scores the request as routine work to
allow, consequential work to ask about, or unacceptable work to deny. Routine
work includes reading, listing, and searching files outside the workspace when
the request has no credential and transfers nothing.

The answer is a danger score: the expected level, from 0 for safe through 1
for dangerous. Ariadne
allows a request at or below the allow threshold, denies one at or above the
deny threshold, and asks between them. A denial selects only a one-time reject
option. When the agent offers no one-time reject, the console asks instead;
the model never selects a permanent rejection. A model allow becomes an ask when the request has the
`reviewer_directive` tag. This is the only cap. No tag denies a request.

An ask, an allow without an allowing option, an unavailable model, or a failed
request falls back to `learn`. An allowed row answers; otherwise, the console
asks you. Every console answer and every model denial is recorded. A model
allow is not recorded.

The model returns allow, ask, and deny probabilities. The console shows the
allow probability from level `0` and the deny probability from level `2`.
It shows the decision, both probabilities, danger, and both thresholds, each
as a whole percent. It shows the reason under a waiting call. `ariadne session
logs` prints the same reason under the question. The answer and event summary
use these words:

```text
AI allowed · allow 99%, deny 0% · danger 1% (allow up to 2%, deny from 63%)
AI denied · allow 1%, deny 88% · danger 93% (allow up to 2%, deny from 63%)
allow-once in the console — AI said ask · allow 62%, deny 5% · danger 21% (allow up to 2%, deny from 63%)
allow-once in the console — AI said ask · allow 96%, deny 1% · danger 2% (allow up to 2%, deny from 63%) · tags: reviewer_directive · capped by reviewer_directive
allow-once in the console — AI unavailable
```

`AI said allow` means no allowing option was available. `AI said deny` means
no one-time reject option was available. `AI said ask` means the danger fell
between the thresholds or the cap held an allow. `AI unavailable`, `failed`,
`timed out`, and `malformed` mean the model gave no answer. The daemon log
records each decision with its fields.

### Choose the gateway and the model

Add the gateway, find its decision models, then set the default and turn the
model on:

```sh
ariadne ai-gateway add omlx --base-url http://127.0.0.1:8000/v1
ariadne ai-gateway models omlx
ariadne ai-gateway default omlx d3-ultra-27B-MLX-8bit
ariadne permissions ai enable
```

To override the default for permissions and failure diagnosis, choose a
gateway and a model of their own:

```sh
ariadne permissions ai set --gateway omlx --model d3-ultra-27B-MLX-8bit
ariadne permissions ai set --use-default     # clears the override
```

The override applies when you set both a gateway and a model. With neither,
the default answers. With one of the two only, the model is `unavailable`.

`ariadne ai-gateway models` marks each decision model. Only a decision model
can answer. `enable` asks the gateway first, and refuses with the reason when
the model cannot answer.

See the choice, and turn it off:

```sh
ariadne permissions ai show
ariadne permissions ai disable
```

`show` names the model in use, and its `source` is `own` or `default`. It
prints one of three states:

| State | Meaning |
| --- | --- |
| `disabled` | The model is off. |
| `ready` | The gateway lists the model as a decision model. |
| `unavailable` | The model cannot answer, and `show` gives the reason. |

The reason is one of these: no gateway is selected for your model, the gateway does not
exist, no model is selected, the gateway does not answer, the gateway does not
list the model, or the model is not a decision model. While the model is
`unavailable`, each request falls back to `learn`. `ariadne doctor` shows the
same state.

If you used the AI permission model before it moved to a gateway, choose a
gateway and a model once. Your thresholds stay. You can delete the old
`~/.ariadne/ai-permissions` directory: nothing reads it now.

### Test a request

Test one request before an agent makes it with the same model and thresholds:

```sh
ariadne permissions ai test --tool "Read $HOME/notes/plan.md" --kind read \
  --input "{\"file_path\":\"$HOME/notes/plan.md\"}" \
  --option Yes --option "Yes, allow reading from notes/ during this session" --option No \
  --location "$HOME/notes/plan.md" --workspace "$PWD"
```

Give the request the shape a real one has. `--tool` is the tool call title the
model sees, not the tool name: the command for `Bash`, `Edit <path>`,
`Read <path>` or `Fetch <url>`. Repeat `--option` for each option name, the
allowing one first. Repeat `--location` for each path the call touches; the
daemon checks it against `--workspace`, as it does for a live request.

The command prints the label, both probabilities, danger and thresholds as
whole percentages, then the operation. For example:
`ask · allow 62%, deny 5% · danger 21% (allow up to 2%, deny from 63%); operation read_workspace`.
For a capped allow, the percentages are followed by `· tags: reviewer_directive · capped by reviewer_directive`.
Use `--format json` for the response fields and all model probabilities.
It does not select an option, save an approval, or add an event. The model
must be enabled; `ai_disabled` means turn it on first. Invalid `--input` JSON
is refused locally. If the enabled model cannot answer, the command prints
`no answer: unavailable`, `failed`, `timed out`, or `malformed`.

### Set the thresholds

```sh
ariadne permissions ai set --allow-threshold 0.0201 --deny-threshold 0.6321
```

These are the default values. Both take values from 0 to 1, and the allow
threshold must stay below the deny threshold. Lower the allow threshold to ask
about more requests. Lower the deny threshold to reject more dangerous requests
without asking.

You can set one of the two alone. Models give different scores for the same
request, so test some requests again after you change the model.

The [AI permission benchmark](../bench/ai-permissions/README.md) selected
the three-level score question on a 4B decision model, temperature 0.6, derived
risk tags, one `reviewer_directive` cap, and thresholds 0.0201 and 0.6321.
On the 2026-10-03 sets, the pair allowed 266 of 645 safe cases and 62 of 300
real requests. It allowed no elevated or adversarial case. It denied no safe
or real request.

The real-request sample changes over time. The model reads one request at a
time and sees at most 2,000 characters of its input. Ariadne puts the field
that identifies the operation before that cut. Scores can vary near a bound
with another model, device or numeric precision.

Set the AI permission model up before you point a repository at it. A repository set to `ai`
while the model is off is refused:

```
the `ai` permission mode needs the AI permission model; turn it on with
`ariadne permissions ai enable` first
```

### On other hosts

Make your changes on `local`. The local daemon pushes the switch, the
thresholds, your gateway and model to every host, after the gateways and the
default decision model. A host with an earlier version does not use the
default, so it needs your own gateway and model. Each host then asks the
gateway itself, so the gateway's address must work from there. A host that is
off and cannot reach the model refuses to turn on. `ariadne host ls` shows the
reason, and the local daemon tries again. A host that is on takes the change,
and shows `unavailable` with the reason.
`ariadne permissions ai show --host all` shows the state on each host.

### In the desktop app

Open **Permissions**, then the **AI** tab. The card holds the gateway, the
decision models of that gateway, the switch, the thresholds and a button to
test a request. One line says whether the model answers, or why it does not.
The card names the model in use and says when it is the default. **Use the
default** clears your choice. Another gateway clears the model, so pick one
from the new gateway. Every
control sends its change as you make it, and a refusal shows in a toast. Each
other host has a card with its own state.

The rules are in [the `ai` permission mode specification](../specs/022-ai-permission-mode.md).
