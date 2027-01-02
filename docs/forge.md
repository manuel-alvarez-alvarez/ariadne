# The forge integration

Ariadne works with a repository's forge — GitHub, through `gh` — once you
enable it. Enabled, a request a
task's landing column opens is kept by that column's agent until a human or GitHub
merges it, a request asking for your review is yours to start Ariadne's
review of, by hand, whenever you choose, and a request of your own that no
task opened is yours to ask Ariadne to keep by hand too; no agent runs a
forge command itself, and none approves on the forge or merges anything.

## GitHub auto-merge

Enable **Allow auto-merge** in the GitHub repository settings.
Add required status checks to the base branch ruleset.
Without required checks, GitHub can merge before CI ends.

Enable auto-merge in the Desktop repository settings, or run:

```sh
ariadne repo update <repo-id> --auto-merge true
```

The setting starts off for all repositories. Use `--auto-merge false` to disable it.
The daemon asks GitHub once for each task request in a column with a `request-merged` gate, unless a check of the head has failed.
The request title must be a Conventional Commit subject, or the daemon does not ask.
GitHub uses squash and the request title as the commit subject.
A refusal appears in the task events. A human can still merge the request.
GitHub refuses a request that is already clean, for example one whose checks have all passed; a human merges that one.
The keeping agent continues its review, CI, and branch upkeep duties.

## Enabling it

```sh
ariadne repo update <repo-id> --forge on
```

or on registration, with `ariadne repo add <path> --forge on`. Enabling
needs `gh` signed in to the remote's host already — `gh auth
login` — and probes it with `auth status`; `gh` not installed, or not
signed in, refuses the enable with 409 `forge_unauthenticated` and its own
message. A remote on `github.com` is GitHub; another host is GitHub
Enterprise once `gh` is signed in to it. With no remote Ariadne can read
as GitHub, the enable is refused with 409 `forge_unavailable`.

On success Ariadne stores the login `gh` is signed in as: `gh api user
--jq .login`. Every comment and every review Ariadne posts from here on is
posted as that account, never as you. `ariadne repo inspect <repo-id>`
prints the detected remote, whether the integration is on, and the stored
login; `ariadne repo ls` has a FORGE column, `<kind> <owner>/<name> on|off`.
The desktop app's repository dialog has one switch, "GitHub integration",
once a remote was detected — while editing, off the repository's own stored
row, and while registering, off a probe of the path field itself, since
nothing is stored yet — with the detected repository, the CLI and the
login beside it.

The same checkout — the same host, owner and repository name — can only be
enabled on one registered repository row at a time, even registered twice
under two base branches. To work on another base, do not register the checkout
again. [Name the base](how-it-works.md#name-a-base-branch) on the goal or the
task.

## Every review starts manually

Enabling turns no review on by itself, and there is no repository-wide
setting that does: every review, whether a request of yours or one asking
for your review, starts the moment you ask for it, on a model and an
effort you pick for that request alone — see [What a `pr-reviewer` session
does](#what-a-pr-reviewer-session-does) below. With nothing asked, a
request asking for your review gets no detail fetch — Ariadne still lists
it, but reads none of its comments or checks.

A request of yours opened by a task needs no asking at all: the agent of
the task that opened it keeps it, on that agent's own model.

## The daemon talks to the forge, never the agent

Every call to `gh` — opening a request, reading its comments and
checks, posting a reply or a review, registering a webhook — is the
daemon's own, run as a child process on `gh_bin` (see
[Configuration](configuration.md)). No agent ever runs `gh`
itself: the briefing that opens a request names no forge command, and the
agent keeping its request, or a `pr-reviewer` session, reaches the forge
only through the tools its session lists — never a shell.

## How a landing column keeps its request

A task that lands by a request does not finish when its request opens. Its
landing column is gated on `landed`, with the [landing](workflows.md#the-develop-review-land-workflow)
`pr`, or on `request-merged` in a workflow of your own.
That column's agent keeps the request until a human or GitHub merges it, or a human closes it,
with the `pr-babysit` skill. Opening it needs the
integration on: with it off, `open_pull_request` is refused with 409
`forge_disabled`, since nothing would read the request for the agent.
Every request this column opens starts as a draft. Replies and inline
review findings post directly to the forge.

The agent never polls: that rule sits in the session rules of its seat, not
in the skill. The daemon reads the forge and prompts its own session each
time the request has news — a new comment, a check that turned to failure
or back to green, a base branch ahead of the head, a changed review
decision, a merge, or a close — and leaves an idle agent alone in between.
A session that starts with the request already open — after a restart —
skips straight to reading that news instead of opening the request again.

The agent batches all accepted asks, suggestions and failures its change causes in each wake.
It pushes once, then replies once per comment.
A fix gets `Fixed in <short sha>:` and one sentence on what changed.
Kept code gets `Not changed:` and one sentence on why it stays.
The agent **answers each inline review comment once, in the shape it
calls for**: a requested change goes onto the branch as a new commit, with
the changed tests and lint run again before it is pushed, and the reply
names the commit or says why the code stays; a question gets one short
sentence; a thanks gets no reply; a follow-up in a thread it already
answered gets a new answer; and a reviewer's `Still there:` reply gets one
more try, verified at the head — a second fix or a reason the code stays
— and a second rejection goes to you without another reply or fix. It also answers,
once, a comment of yours on the conversation: it cannot reply twice to
the same one, and it cannot reply to its own earlier words there. It
posts no status comment. A
finding that carries a suggestion block the agent accepts is applied as
given, and rewritten only where it fails to compile or pass; one it does
not accept keeps the code, with a reply that says why. It **resolves no
thread**: resolving a thread, once its reply satisfies you, is yours to
do. A failed check it fixes only where the request's own change causes
it; a failure from the base branch, a flaky test or the forge goes to
the orchestrator — or, for a keeper, to you — and it changes nothing for
it. It never pushes to another branch. Before it runs the checks of the
files a fix changed, it integrates a moved base branch
inside a fix batch, for confirmed conflicts or when news says the forge requires it.
Confirmed conflicts wake the babysitter even with pending checks and no reviewer comment.
The babysitter resolves them with the conflict-resolution skill, updates the base and pushes.
An ordinary base advance alone does not require a branch update.
It follows the repository's history rules. Where those rules require a
linear request branch in words, it rebases; otherwise it merges.
After a merge, it pushes normally; a base update with no fix runs no
check of its own, since the push hook and the forge's checks run anyway.
After a rebase it pushes the request's head branch with a lease pinned
to the tip it fetched.
It keeps every commit others added. It never force-pushes main.
The daemon marks your checked draft ready for review automatically.
It promotes from current forge evidence: successful checks, clean mergeability and no unanswered comments.
Comments reach the keeping agent immediately. A new head from another person also reaches it once.
A head that matches the agent's worktree is its own push and sends no prompt.
A review on the same request still receives its new-head round.
Failures and final states arrive immediately.
Use `ariadne pr babysit <repo> <number> --again` to wake a keeper now.
In the app, select **New babysit turn** in the **⋮** menu of the panel.
This also works on a request a task keeps.
Once you merge the request, the agent brings the base
branch up to date and completes the column, which finishes the task when
nothing follows it, or hands on to the next column; a request closed unmerged
fails the task. Should the agent fall quiet once it has read the merge, the
daemon advances or finishes the task itself and stops the agent.

A request of yours that no task opened — one you opened by hand — is listed
too, and nobody keeps it until you ask Ariadne to babysit it; see [What a
`pr-babysit` keeper session does](#what-a-pr-babysit-keeper-session-does)
below.

## What a `pr-reviewer` session does

A request gets a review session of its own once you ask for one — at
once, even while it is still a draft — staffed on the pin you gave that
ask, in a worktree detached at the request's head rather than a branch of
its own.
The first briefing asks for a review of the current head.
A new head starts another round immediately, on your requests and another author's requests.
A reply from the other side in a thread with an Ariadne review comment also starts a round.
Each reply starts only one round.
A new forge review request starts one when your assignment changes from absent to present.
Select **New review turn** in the **⋮** menu of the panel to request a round now.
You can also run `ariadne pr review <repo-id> <number> --again`.
Each round waits for the session to become idle, then moves its worktree to the current head.
Comments in other threads, conversation comments, checks and review decisions start no round.
The reviewer reads its threads during each round.

Nothing starts that session on its own: the request is tracked the moment
it is seen, and Needs attention offers **Review needed**, naming the
repository and the request, until you ask. A head branch git itself
refuses as a ref name starts no worktree and no session either: Ariadne
gives up on it at once, the same way it gives up on a session that never
comes back, and Needs attention names the request until you look. A review
and a babysit session keep separate recovery items on the same request. You ask the same way on a
request of your own, too: open either kind of request in the desktop app's
Pull requests tab and select **Start review** in the **⋮** menu of its panel. The dialog asks
what the reviewer runs on — a model and an effort — and which skills it
loads: `pr-reviewer`, its own playbook, is always on and is all it starts
with; any other skill can join it. The same is `PUT
/v1/repositories/<repo-id>/pull-requests/<number>/ariadne-review` with
`{"asked": true, "model": "<agent:model>", "effort": "<effort>", "skills":
[...]}`, from the CLI as `ariadne pr review <repo-id> <number> --model
<agent:model>`: `--model` is required, since there is no repository
setting to fall back to. The session starts rounds under the rules above.
It posts its review as a comment on your own request, since no forge takes a change
request from a request's own author. Starting it closes the dialog and,
once the daemon has the agent up, opens that session's console in the
panel. **Stop review**, in the same menu, takes it down. Starting a review makes one task with
no goal, on one fixed `review` column, and that task's agent is that session:
the panel links it as **Review task**, and it shows on the board like any
other task without a goal. It finishes when the request merges. A close
without merging fails it. **Stop review**, or cancelling the task, cancels it; see [Pull request reviews and babysits](workflows.md#pull-request-reviews-and-babysits).
The model must have a rank that column allows. The panel's Sessions tab lists the
review session, and the task's keeping agent where a task opened the
request; picking one opens its console in the panel.

It posts its findings at one of three priorities:

| Priority | Meaning |
| --- | --- |
| P0 | a critical risk to behavior, data or security; must change before the request lands |
| P1 | a proven defect, unmet requirement, or written repository-rule violation; must change |
| P2 | an optional improvement |

The reviewer reads the request's purpose and linked issue before the diff.
It judges that ask with fresh checks at the reviewed commit.
It checks test integrity and tries to disprove each finding before posting.
Claims from the author do not prove correctness.

Each round posts one `comment` review with only new inline findings.
Each finding opens with `**[Pn] Title**`, then a concise explanation.
`To reproduce:` gives steps where needed.
An unsuccessful reproduction keeps its priority and states `Unverified:` with the reason.
A defect outside shown lines uses the shown line that causes it.
A one-line fix can carry a suggestion block.

The body starts `Reviewed <short sha>.`.
It gives at most two sentences on the change and main risk, then one sentence per new finding.
It ends `Changes required: <what>.` or `No change required.`.
It carries no check line or finding list, even with zero findings.
The console result starts `Reviewed <sha>: comment with <n> findings.`.
It adds applicable finding, thread, check, failed tool and unrelated defect lines.

Each round reads the threads the reviewer opened.
The reviewer verifies `Fixed in <short sha>:` at the head and resolves fixed findings silently.
A failed fix gets one `Still there: <what the head shows>.` reply.
A P2 kept with `Not changed:` is resolved.
The first P0 or P1 rejection gets one current-head reproduction, or a withdrawal and resolution.
The second rejection escalates the first comment through `escalate_comment` and gets no further comment.
You see that thread in [Needs attention](#needs-attention-an-unassigned-review-an-escalated-thread).
Each question gets one sentence. Thanks gets no reply.
The reviewer leaves threads another login opened.

A separate critic session is a later idea. It is not a current feature.

## What a `pr-babysit` keeper session does

The daemon marks your checked draft ready for review when you keep it by hand.

An open request that no task opened can be kept by hand: call `PUT
/v1/repositories/<repo-id>/pull-requests/<number>/ariadne-babysit` with
`{"asked": true, "model": "<agent:model>", "effort": "<effort>", "skills":
[...]}`, from the CLI as `ariadne pr babysit <repo-id> <number> --model
<agent:model>`. `--model` is required, the same way `pr review`'s is. A
request a task opened cannot be babysat this way: asking is refused with
409. The model must have a rank the [fixed `babysit`
column](workflows.md#pull-request-reviews-and-babysits) allows, else the ask is
refused with 400.

Ask the same way from the desktop app: open a request of yours that no
task keeps in the Pull requests tab and select **Start babysit** in the
**⋮** menu of its panel. The dialog asks the model and the effort the
keeper runs on, and which skills it loads beside `pr-babysit`, its own
playbook, always on; any other skill can join it. Starting it closes the
dialog and, once the daemon has the keeper session up, opens that
session's console in the panel, the same way starting a review does. An
**Ariadne babysitting** pill marks the panel while one runs, beside
Ariadne reviewing, and the row shows a **Babysit** row whose pill links to
the keeper session. **Stop babysit**, in the same menu, takes it down. Starting makes one
task with no goal, on one fixed `babysit` column, and that task's agent is
the keeper session: the panel links it as **Babysit task**, and it shows on
the board like any other task without a goal. A merge finishes it. A close
without merging fails it. **Stop babysit**, or cancelling the task, cancels it. The panel's Sessions tab lists the keeper
session beside a review's.

The keeper session loads `pr-babysit` — the same skill a task's `pr`
column stages — and any other skill you pick. Its worktree is a local
branch of its own, `ariadne/keep-<id>`, cut from the request's head, never
a detached checkout: the keeper commits a fix there and pushes it onto the
request's own head branch. The same refusal a reviewer's own spawn makes
holds here too: a head branch git itself refuses as a ref name starts no
worktree and no keeper session. A keeper launch or later report clears its
own item and does not clear a reviewer's item on the same request. It hears
the same news a task's keeping agent
does — a comment of the other side, a failed check at final rollup,
a confirmed base conflict, a `mergeable` that reads `behind`, a merge or a close — and replies and fixes the same
way.
It reports no readiness, marks no draft, posts no status comment and leaves threads open.
It asks you once about a failure the request did not cause and fixes none. Unlike a self-review,
which only ends when you stop asking, babysitting also ends on the merge
or the close: the session, its worktree and its branch all go.
`ariadne pr babysit <repo-id> <number> --stop` takes it down early.

## Nothing approves or merges in your name

No session can post an approval or merge a request — there is no tool for
either. `pr-reviewer` posts every round as a `comment`, never an
approval; the approving call, and the merge, are always yours. Ariadne
holds no approval of its own for a request. The one
thread a session resolves is a review thread it opened itself: on a later
round, once a push fixed that finding, it replies and resolves it. Every
thread anyone else opened stays yours to resolve.

## Needs attention: an unassigned review, an escalated thread

Two things reach Needs
attention, in `ariadne attention` and the desktop app's attention
strip, each naming the request's title, its repository, the one action that
clears it and how long it has waited, and each linking to the request's own
panel:

- **Review needed** — a request that asks for your review and has no
  review asked yet: see the previous section for starting one by hand.
- **An escalated thread** — one item for each review thread the keeping
  agent or the reviewer escalated with `escalate_comment`, because the two
  disagree. The item names the thread by its path and its first line, and
  gives the agent's reason. Ariadne posts nothing on the forge for it.
  Answer or resolve the thread on the forge: a resolve, or any later
  comment in the thread, clears the item.

## Webhooks: a delivery wakes the daemon, the daemon wakes the agent

Every daemon runs a webhook listener, bound to `webhook_listen` (default a
random free loopback port) and separate from the REST API: it serves only
`POST /webhooks/github/<repository-id>`, and nothing else — no `/v1`, no
documentation. Each delivery is checked against the integration's own
secret, constant-time, with GitHub's `X-Hub-Signature-256`. A missing or
wrong one gets 401 and triggers nothing. An authenticated delivery gets
202; one that is not a connectivity-check `ping` wakes one fetch of the
repository — it never applies the delivery's payload directly.

Ariadne registers the hook itself, once it has a public URL to give the
forge: `webhook_public_url` in `config.toml`, or the tunnel below.
Reconciliation creates a missing hook and updates one whose URL changed,
with no step of yours on the forge.

Each enabled integration's webhook sits in one of three states:

| Webhook state | What it means | Fetch mode |
| --- | --- | --- |
| `live` | the hook is registered and reachable | `WakeOnly`: a delivery wakes the next fetch, no timer |
| `polling` | no live hook yet — nothing gives the forge a URL to register against (no `webhook_public_url`, and the tunnel down or switched off), or the forge refused the last registration | `Timer`: an immediate fetch, then one every poll interval (5 minutes unless the repository sets one) |
| `failed` | a hook that was `live` broke on a later update or deletion the forge refused, while its URL still reached it | `Timer`, same as `polling` |

### Turn the webhook off, or change the poll interval, for one repository

Each repository has its own webhook switch and poll interval. The switch is
on by default. Turn it off where you do not want a hook on that repository:
Ariadne registers none, deletes one it registered before, and the
integration reads `polling` with no error. It polls on its timer, whatever
the tunnel does. Turn it on again and Ariadne registers the hook as for a new
enable.

The interval is the wait between timer fetches, in whole minutes from 1 to 60.
Empty means 5. It applies while the integration is `polling` or `failed`; a
`live` hook has no timer. A change takes effect at once, with no daemon
restart.

```sh
ariadne repo update <repo-id> --webhook off
ariadne repo update <repo-id> --poll-interval 15
ariadne repo update <repo-id> --reset-poll-interval
```

In the desktop app, the repository form shows the **Webhook** switch and the
**Poll interval** field for an enabled integration. With the switch off the
Webhook pill reads green `polling` while the last fetch works, and its
tooltip says the webhook is off for this repository and gives the interval.
`ariadne repo inspect` prints `webhook` and `poll interval`.

A hook that is `live` has no timer: a delivery that never arrives there
waits on the next wake, whatever triggers it — another delivery, or
`ariadne pr refresh` (the desktop app's own Refresh button is gone while
every repository in view is live; see below). A tunnel that is down, or a
hook the forge refuses, moves the integration to `polling` or `failed`, and
there a missed delivery costs only the wait for the next timer fetch.
`repo inspect` prints the hook's `state`, `url`, `error`, the time of the
last delivery and the last fetch failure under the forge block; the
repositories table shows them as one pill, below.

Each fetch reads every open request of the repository, and which of them
ask for your review, and the open issues too: where the issues moved since
the last read, the desktop app reads them again on its own.

Ariadne never asks one forge host for more than two fetches at once: every
repository on the same host — `github.com`, or a GitHub Enterprise host —
shares that cap, whether its fetch started at startup,
on the five-minute timer, or on an explicit wake. A repository whose fetch
would push past the cap simply waits its turn, and runs the moment one of
the other two finishes, fails, or is cancelled by turning its integration
off mid-fetch; a repository on a different host is never held up by it.
This traffic limit is independent of each repository's own webhook state
and polling traffic above.

## The tunnel

With no `webhook_public_url` configured, Ariadne can open its own tunnel so
a forge on the public internet reaches your webhook listener without one. The
tunnel is a [smee.io](https://smee.io) channel. GitHub posts each delivery to
the channel, the daemon holds the channel's event stream open, and it passes
each delivery on to the listener. No Node or `smee` binary is needed.

Each hook is registered as `https://smee.io/<channel>?route=/webhooks/github/<id>`.
The channel is a random 22-letter name, picked the first time the tunnel
opens and kept, so the hooks' URL survives a restart.

Two things come with smee.io that you should know before you turn it on:

- **A channel is public.** Anyone who knows its URL can open it and read
  every delivery while it happens, private repositories included: request
  titles, bodies and comments. The random name is the channel's only
  protection, so treat the URL as a password. Where that is not acceptable,
  set `webhook_public_url` to a tunnel you control instead.
- **A delivery is passed on as smee.io re-serializes it.** smee.io parses
  each body and sends it as compact JSON, not as the bytes GitHub signed.
  GitHub's own payloads are compact already, so the signature check holds.
  A body that comes back different fails the check, and that one delivery
  is lost. See [Troubleshooting](#troubleshooting).

A brand-new installation starts with the switch off: every enabled
repository polls on its five-minute timer until you turn the tunnel on
yourself. Upgrading to this release turns it off too, once, even where it
was already on; after that one-time move, the switch is yours again, and
every later restart leaves your choice alone.

```sh
ariadne forge tunnel
ariadne forge tunnel on
ariadne forge tunnel off
```

`ariadne forge tunnel` with no argument prints `switch` (`on` or `off`),
`state` (`up <url>`, `down`, or `off`), `listen` (the bound listener
address), `since` and `error` (each `-` where there is nothing to show). In the
desktop app, **Settings** (the gear in the header) has the **Webhook tunnel**
switch, what it does, and its state: "Tunnel up" with the URL, "Tunnel down"
with the error, or "Tunnel off". The repositories table's Forge column
shows a webhook pill for each enabled repository: `smee` while the tunnel is
switched on, `polling` while it is off. It is green while that works and red
when it does not; hover it for the hook URL, the error, or how to turn the
tunnel on. The pill beside it names the forge, and reads `GitHub · off` while
the integration is disabled. `ariadne repo inspect` prints the same, with the last fetch
failure as `fetch error`.

Where nothing gives the forge a fixed URL, the tunnel's own state decides
which webhook state above an enabled integration can reach: `up` lets
reconciliation register the hook and reach `live`; `down` holds every
integration on `polling`, since there is nowhere for the forge to deliver
to. `off` by the switch does the same. `off` because `webhook_public_url` is
set is different: the tunnel itself runs nothing, but reconciliation
registers the hook against that fixed URL instead, and an integration
reaches `live` and `WakeOnly` through it the same as through an open tunnel.
`failed` is a third kind of trouble: a hook that was `live` broke on a
later update or deletion the forge refused, while a public URL still
reached it. It does not survive a tunnel outage — the moment that URL goes
away, reconciliation moves the integration to `polling` instead, with the
outage as its recorded error, overwriting whatever `failed` held; see
[Troubleshooting](#troubleshooting).

Off by the switch closes the tunnel and leaves every hook registered with
the old URL — the switch creates and deletes nothing on the forge by
itself, it only decides whether the URL behind an existing hook is
reachable. A tunnel that drops reconnects on its own, forever, with a
backoff starting at one second and capped at 60; once it is back, Ariadne
updates the hook's URL if it moved and fetches once to catch up on whatever
a delivery could not reach it with.

## The Pull requests tab and adding a request by hand

The desktop app's **Forge** screen opens on its Pull requests tab, which
lists every open request of your enabled repositories. **All**, **Mine**
and **Review requests** narrow it; a repository picker and a text box —
the number, title, description, author or branch — narrow it further, and
every filter stays in the address. The requests are grouped under their
repository. Rest the pointer on an icon or a pill to read what it says. The icon before
the title is the request's state: open or draft. Under the title are the
number, which links to the forge, and the author ("by you" on a request of
yours). **CI** shows the checks as a pill. **Approval** has two rows:
**Forge**, the forge's review decision, and **Ariadne**, Ariadne's review of
the newest commit, each with a pill. The icons and colours mean the same in
all three:

| Pill | CI | Forge | Ariadne |
| --- | --- | --- | --- |
| Green, check | Passing | Approved | No changes required |
| Red, cross | Failing | Changes requested | Findings |
| Blue, open ring | Running | | In progress |
| Amber, clock | | Review required | |
| Amber, triangle | | | Incomplete |
| Grey, dash | No checks | No decision | No review |
| Grey, question mark | Unknown | Unknown | Unknown |

**Ariadne work** links the sessions that work on the request, as pills in two
rows. Each pill has the colour of its host. The first holds **Task**, the
session of the task that opened it, or **Babysit**, the keeper that babysits
it by hand. The second holds **Review**, Ariadne's review. A row with no
session is empty. Click a pill to open the session. With more than one host, a row has one link for each
host, with the host's icon.
The row ends in how long ago the request moved. The **…** button at the end
of a row offers the panel's controls without opening the panel. A click on
the number opens the request in the forge. A click anywhere else on the
row opens the request's panel — its state and checks, its facts (the
repository, the branches and the head commit, each with a copy button for
its name or id, the author, the unanswered comments, and links to the forge
and to each failed check), its description rendered, and its
sessions. The **⋮** menu of the panel holds **Start review** and **Stop
review**, and, on a request that no task keeps, **Start babysit** and **Stop
babysit**. While a review or a babysit runs, the menu also holds **New review
turn** or **New babysit turn**. The list uses each
repository's last fetch. Opening a request reads its panel from the forge.
Both update as a fetch finds a change. While a repository in view polls, or
its webhook is down, **Refresh** asks for a fetch now; with every webhook
live there is nothing to refresh, and the button is gone.

```sh
ariadne pr ls --repo <repo-id>
ariadne pr ls --mine
ariadne pr ls --review-requests
ariadne pr inspect <repo-id> 42
```

`ariadne pr ls` lists every open request, `--mine` your own and
`--review-requests` the ones that ask for your review, as the tab's
three choices do, and `ariadne pr inspect` reads one whole.

## What Ariadne keeps of a request

Ariadne stores no forge content permanently. It holds titles, descriptions,
branches, checks and comments in memory from a fetch, and discards them on a
restart. Request lists use that last fetch; opening a request and the agent
tools `get_pull_request`, `list_comments` and `get_comment` read the forge at
the call.

It keeps a small record of a request only while it works on it: the request
a task opened, a request that asks for your review, and one of yours you
asked it to review or babysit. The record is
its own bookkeeping — which task keeps the request, what each agent was
told, the head last reviewed and a mark per comment it told or its review posted. Once the request merges or closes
and its work is taken down, the record goes, so an ended request takes no
room. The sessions that ran on it stay, with their history and spend.

Nothing adds or removes a request by hand, in the desktop app or the CLI:
it all happens on its own.

## The issues screen and `task create --from-issue`

```sh
ariadne issue ls --repo <repo-id>
ariadne issue ls --repo <repo-id> --all
```

lists open issues from an enabled repository — by default only the ones
assigned to the login the integration stored, or every open one with
`--all`. The Issues tab of the desktop app's **Forge** screen does the same,
with a repository filter, an "Assigned to me" toggle on by default, a text
box over the title and description. Its rows have the look of the Pull
requests rows: the title links to the issue, with its number and repository
under it, then the labels as plain text, the assignees, the age and **Create
task**. On a narrow window, or beside a pinned panel, the rows of both tabs
fold into lines rather than scroll sideways. It reads the issues again on
its own when a fetch finds they moved, and offers **Refresh** only while a
repository in view polls or its webhook is down.

```sh
ariadne task create --from-issue https://github.com/owner/repo/issues/7 \
    --model claude-acp:<model-id>
```

reads the issue and uses its title and body where `--title` and `-d` are
not given, and keeps the issue's URL on the task. The agent that opens the
request is told to say `Closes <url>` in its body, so merging the request
closes the issue with it. A merge into a
[named base](how-it-works.md#the-first-landing-on-it) other than the default
branch does not close the issue. `ariadne task inspect` and the
task panel both give the issue. In the desktop app, **Create task** on an
Issues row opens the New dialog with the description, the repository and the
host of the issue. The task takes the title of the issue, and the default
workflow of the repository. Each model starts at the one of your last task on
that workflow, where that host has it. `local` creates each task, so **Create
task** is disabled where `local` has no checkout of the repository.

## Troubleshooting

**Enabling, or a later edit, is refused with `forge_unauthenticated`.**
`gh` is not installed, or not signed in to the remote's host.
Run `gh auth login` for that host, then enable again;
the refusal carries `gh`'s own message, not a generic one.

**The Webhook pill reads `polling` in amber, with an `error` about rights.**
GitHub refused the hook, often with "Not Found (HTTP 404)". A webhook
needs two things, and either one can be missing:

- admin rights on the repository, a broader grant than opening requests or
  posting reviews needs. Sign in as, or ask, an account that administers it.
- the `admin:repo_hook` scope on the `gh` token. Add it with
  `gh auth refresh -h <host> -s admin:repo_hook`, where `<host>` is the
  forge host, such as `github.com`.

Until then the repository keeps working on its `Timer` fallback: nothing is
lost, only slower. Each timer fetch tries the hook again first. The first
try that works makes the hook `live`, with no daemon restart. To stop the
retries, turn off the webhook for this repository, with the switch in its
form or `ariadne repo update <repo-id> --webhook off`. It then polls with no
error.

**The webhook reads `failed`, with an `error`.**
A hook that was `live` broke on a later update or deletion. Ariadne keeps
its ID and polls on the timer, and the next URL change or enable retries it.

**The tunnel reads `down`.**
This is Ariadne retrying on its own with a capped backoff, not a fixed
failure: every enabled repository keeps fetching on its timer in the
meantime. If it never comes back, check your network can reach
`tunnel_host` (default `https://smee.io`); a firewall or proxy that
blocks outbound connections to it keeps the tunnel down forever. An open
stream that hears nothing for 90 seconds, not even the server's ping, also
counts as down, and the daemon reconnects.

**The tunnel is `up` but a change did not arrive.**
The daemon logs `the listener refused a delivery through the tunnel` when
a delivery's signature did not match the body as smee.io passed it on. That
delivery is lost, but the next one wakes the fetch, and that fetch reads
everything the forge holds. Until then, `ariadne pr refresh` fetches at once.

**The tunnel reads `off`.**
With `webhook_public_url` set in `config.toml`, this is expected and nothing
to fix: the tunnel opens no URL of its own, whatever the switch says, and
hooks register against that fixed URL instead. With no such key, it is
either the switch (`ariadne forge tunnel off`) or no repository having the
integration enabled yet — turn the switch back on, once something needs
it.

**Enabling is refused with 409, naming another repository.**
The same checkout's remote — the same host, owner and name — is already
enabled on that repository row, commonly the same checkout registered a
second time under another base branch. One forge repository is enabled on one
row at a time. Work from that row. For another base branch,
[name the base](how-it-works.md#name-a-base-branch) on the goal or the task. To
use the new row instead, disable the integration on the other row first.

For Ariadne, only main requires linear history. Merge main into published PR branches and push normally.
Never rebase published Ariadne PR commits. Never force-push main.
Require GitHub CI on the current PR head before a GitHub squash merge.
Other repositories retain their explicit direct-landing and PR policies.
