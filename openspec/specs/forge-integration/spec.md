# Forge integration Specification

## Purpose

Which forge a repository's remote is on, and whether Ariadne works with it. The
daemon reads the forge off the checkout's remote. The user enables the
integration.

In scope:

- the detection of the remote
- the forge row of a repository
- the switch
- the forge CLI client
- the `gh_bin` key
- the command-line and desktop surfaces over them

Out of scope:

- what a repository is (`repositories-branches-and-worktrees`)
- how a task ends and the forge it publishes to (`workflows`)
- how a pin is checked (`models-effort-and-pins`)
- the command tree as a whole (`command-line-interface`)
- the desktop app as a whole (`desktop-app`)

## Requirements

### Requirement: Manual start of each review
Each review of a request SHALL start manually, on a pin asked for directly on
the pull request's own row (`reviewing-a-request`), never on a repository
setting.

#### Scenario: A repository with the integration on
- **GIVEN** a repository with the integration enabled
- **WHEN** a request is to be reviewed
- **THEN** the review starts on the pin asked for on that request's own row

### Requirement: Forge CLI only
Ariadne SHALL speak to the forge only through the forge's own CLI, `gh`.

#### Scenario: A call to the forge
- **WHEN** Ariadne reads or writes something on the forge
- **THEN** it runs `gh`

### Requirement: GitHub alone in this release
Ariadne SHALL support GitHub alone in this release. Each mention of GitHub or
`gh` names this release's one forge, not a ceiling on the next.

#### Scenario: The forge kinds
- **WHEN** the daemon finds the forge of a repository
- **THEN** the only kind it can find is `github`

### Requirement: Closed set of forge kinds
The forge kind and the forge client SHALL stay closed sets of one variant, not a
hardcoded type or an open string, so that a later forge is a new variant that
each match on the kind must handle, not a string a caller could mistype.

#### Scenario: A later forge
- **WHEN** a later forge is added
- **THEN** it is a new variant of the forge kind and of the forge client

### Requirement: One forge row for a repository
A repository SHALL have at most one forge row, keyed by the repository.

#### Scenario: A repository with a forge remote
- **WHEN** a repository has a forge remote
- **THEN** it has one forge row

### Requirement: Fields of the forge row
The forge row SHALL hold `kind` (`github`), `host`, `owner`, `name`, `remote`,
`enabled`, `login`, `detected_at` and `updated_at`.

#### Scenario: A row with its repository
- **WHEN** a repository with a forge row is read
- **THEN** the row is read with it

### Requirement: No pin on the forge row
The forge row SHALL hold no pin of any kind: the current task-column agent keeps
its request under the rule of `workflows`.

#### Scenario: A repository with a row
- **WHEN** the forge row is read
- **THEN** it has no pin

### Requirement: Lower case of the forge names
`host`, `owner` and `name` SHALL be stored lower-cased.

#### Scenario: A remote with capitals
- **WHEN** a remote's owner or name has capital letters
- **THEN** the row holds them lower-cased

### Requirement: No row with no usable remote
A repository with no usable remote SHALL have no forge row.

#### Scenario: A checkout with no remote
- **WHEN** a checkout with no remote is registered
- **THEN** `forge` is null

### Requirement: Row deleted with its repository
Deleting the repository SHALL delete its forge row.

#### Scenario: A deleted repository
- **WHEN** a repository is deleted
- **THEN** its forge row goes with it

### Requirement: Hook metadata of the row
The hook metadata of the row and the nested block of the answer SHALL follow
`webhooks-and-tunnel`.

#### Scenario: A row with a webhook
- **WHEN** a repository with a webhook is read
- **THEN** its hook metadata has the form of `webhooks-and-tunnel`

### Requirement: Forge kind allowed by the database
The database SHALL allow only `github` as the kind of a forge row: the one value
its forge client can speak to, narrower than an earlier release's constraint,
which also allowed a second forge kind.

#### Scenario: Another kind
- **WHEN** a row with another kind is written to the database
- **THEN** the database refuses it

### Requirement: Narrowing of the first migration
The narrowing of that constraint in place, on the first migration itself, SHALL
be the one named exception to the immutability of a shipped migration
(`install-service-and-release`, "No edit of a shipped migration", which also
says how a database of the earlier constraint fails at open).

#### Scenario: A database of the earlier constraint
- **WHEN** a database that has the checksum of the earlier, wider migration is
  opened
- **THEN** it is refused with the pre-squash message that names the file to
  delete

### Requirement: Choice of the remote
The remote SHALL be `origin`. Where there is no `origin` and the checkout has
exactly one remote, that remote stands in. Any other checkout has no usable
remote.

#### Scenario: The only remote
- **WHEN** a checkout has no `origin` and one other remote
- **THEN** that remote stands in

#### Scenario: Two other remotes
- **WHEN** a checkout has two remotes and neither is `origin`
- **THEN** they name no forge

### Requirement: URL that the daemon reads
The daemon SHALL read the URL Git fetches from, as the checkout configures it:
the first of `git config --get-all remote.<remote>.url`, before any `insteadOf`
rewrite of the machine. A rewrite to a mirror keeps the forge (`hosts`, "URL of
a clone").

#### Scenario: A rewrite to a mirror
- **WHEN** Git rewrites a checkout's URL to a mirror
- **THEN** the checkout keeps its forge, also through each later edit

#### Scenario: A remote with several URLs
- **WHEN** a remote has several URLs
- **THEN** the first one is read

### Requirement: URL forms
The daemon SHALL read the SSH form (`git@host:owner/name`,
`ssh://git@host[:port]/owner/name`) and the HTTPS form
(`https://host/owner/name`), with or without `.git` and a trailing slash.

#### Scenario: A github.com origin
- **WHEN** a repository with an `origin` on github.com registers, in the SSH or
  the HTTPS form, with or without `.git` and a trailing slash
- **THEN** it has `kind = github`, with `owner` and `name` parsed from the URL

### Requirement: Owner and name of a path
The last path segment SHALL be `name`, and the segments before it are `owner`
whole, so a nested group path such as `group/sub` still parses as one owner.

```
A forge that nests repositories under a group path this way would parse here
too, even though GitHub does not use one today.
```

#### Scenario: A nested group path
- **WHEN** the path is `group/sub/name`
- **THEN** `owner` is `group/sub` and `name` is `name`

### Requirement: No forge for a local URL
A local path or a `file://` URL SHALL name no forge.

#### Scenario: A local remote
- **WHEN** the remote URL is a local path or a `file://` URL
- **THEN** there is no forge

### Requirement: Forge of a host
Host `github.com` SHALL be `github`. Another host is `github` when
`gh auth status --hostname <host>` exits 0, else the repository has no forge.

#### Scenario: A GitHub Enterprise host
- **WHEN** `gh` is signed in to another host
- **THEN** that host is `github`

#### Scenario: An unknown host
- **WHEN** `gh` is not signed in to an unknown host
- **THEN** there is no forge

### Requirement: Times of the detection
The daemon SHALL detect the forge at registration, on every
`PUT /v1/repositories/{id}`, and once for every repository at daemon start, off
the request path.

#### Scenario: A changed remote
- **WHEN** a remote URL changed
- **THEN** it is detected on the next edit and at daemon start

### Requirement: Writes of a detection
A detection SHALL write only what changed: a row for a remote that appeared,
none for one that went away, and the new remote for one that moved.

#### Scenario: A remote that went away
- **WHEN** the remote of a repository went away
- **THEN** the repository has no forge

### Requirement: Remote of another forge repository
A remote that now names another forge repository SHALL disable the row and clear
its login: the sign-in and the one-row check were checked against the old one
(see "One row enabled for a forge repository").

#### Scenario: A moved remote on an enabled row
- **WHEN** the remote of an enabled row names another forge repository
- **THEN** the row is disabled and has no login

### Requirement: Event of a row write
Every write of the forge row SHALL publish `repository_updated`, carrying the
repository with its forge (`http-api-event-stream-and-usage`). There is no event
kind of its own.

#### Scenario: A write of the row
- **WHEN** the forge row is written
- **THEN** `repository_updated` carries the repository with its forge

### Requirement: Forge field of a repository
The `forge` of a repository SHALL be `kind`, `host`, `owner`, `name`, `remote`,
`enabled` and `login`, or null where the repository has no row.

#### Scenario: A repository with no row
- **WHEN** a repository with no forge row is read
- **THEN** `forge` is null

### Requirement: Forge field of a repository write
The requests that create and update a repository SHALL take `forge`, an update of
`enabled` alone.

#### Scenario: An enable on an update
- **WHEN** an update sends `forge.enabled`
- **THEN** the forge row takes it

### Requirement: Absent forge field
An absent forge field SHALL be left unchanged.

#### Scenario: No enabled field
- **WHEN** an update sends no `enabled`
- **THEN** `enabled` is unchanged

### Requirement: Unknown forge field
An unknown forge field, `review_model`, `review_effort` and `babysit_model` among
them, SHALL be refused with 422.

#### Scenario: A review pin field
- **WHEN** a write sends `forge.review_model`
- **THEN** it is refused with 422

### Requirement: Forge change with no row
A forge change on a repository with no row SHALL be refused with 409
`forge_unavailable`.

#### Scenario: A checkout with no remote
- **WHEN** a forge change is made on a checkout with no remote
- **THEN** it is refused with `forge_unavailable`

### Requirement: Refused forge write
A refusal SHALL write nothing.

#### Scenario: A refused registration
- **WHEN** a registration with an enable is refused
- **THEN** no repository row is left

### Requirement: One transaction for both writes
The repository write and the forge write SHALL be one store transaction.

#### Scenario: A write of both
- **WHEN** a request changes the repository and the forge
- **THEN** both are written together or not at all

### Requirement: One event after the commit
The request SHALL publish one event after the commit.

#### Scenario: A write of both
- **WHEN** a request changes the repository and the forge
- **THEN** one event is published

### Requirement: Sign-in check on an enable
Enabling SHALL run `auth status --hostname <host>` of the CLI of the kind. A CLI
that is not installed, or not signed in to the host, refuses the enable with 409
`forge_unauthenticated` and the probe's own message.

#### Scenario: A CLI not signed in
- **WHEN** `auth status` exits 1 on an enable
- **THEN** the enable is refused with 409 and the probe's message

### Requirement: Stored login
On success the daemon SHALL store the login:
`gh api user --jq .login --hostname <host>`.

#### Scenario: A successful enable
- **WHEN** `auth status` exits 0 on an enable
- **THEN** the login is stored and one `repository_updated` carries
  `forge.enabled = true` and `forge.login`

### Requirement: Disable clears the login
Disabling SHALL clear the login.

#### Scenario: A disable
- **WHEN** the integration is disabled
- **THEN** the row has no login

### Requirement: One row enabled for a forge repository
One forge repository SHALL be enabled on one repository row at a time. The same
checkout can be registered once per base branch
(`repositories-branches-and-worktrees`), so an enable on a second row that
shares `host`, `owner` and `name` with an enabled row is refused with 409.

#### Scenario: Two base branches
- **WHEN** the same checkout on two base branches enables the integration on one
  row, then on the other
- **THEN** the second is refused with 409

#### Scenario: The first row disabled
- **WHEN** the first row is disabled
- **THEN** the second can enable

### Requirement: Message of the refused second enable
The message of that refusal SHALL name the first row.

#### Scenario: A second enable
- **WHEN** a second row is refused
- **THEN** the message names the first row

### Requirement: Check before the sign-in probe
The daemon SHALL check for an enabled row of the same forge repository before the
probe.

#### Scenario: A second enable
- **WHEN** a second row asks to enable
- **THEN** it is refused with no probe

### Requirement: Check inside the transaction
A partial unique index SHALL enforce the one-row rule again inside the
transaction of the two writes (see "One transaction for both writes"), so of two
enables at once one is refused and changes nothing: no repository field, and no
row on a registration.

#### Scenario: Two enables at once
- **WHEN** two updates enable the same forge repository at once
- **THEN** the refused one changes no field of its repository

#### Scenario: Two registrations at once
- **WHEN** two registrations enable the same forge repository at once
- **THEN** the refused one leaves no repository row

### Requirement: gh_bin key
`gh_bin` SHALL be a key of `<home>/config.toml`, listed by `ariadned --help`.

#### Scenario: A configured key
- **WHEN** `config.toml` has `gh_bin`
- **THEN** the daemon reads it

### Requirement: Value of gh_bin
`gh_bin` SHALL be a path taken as it stands, or a bare name looked up on the
daemon's own `PATH`. With no value it is `gh` on that `PATH`.

#### Scenario: No value
- **WHEN** `gh_bin` is absent
- **THEN** the daemon runs `gh` from its `PATH`

### Requirement: Run of the forge CLI
The client SHALL run the CLI as a child process with no stdin, and gives it 30
seconds.

#### Scenario: A CLI call
- **WHEN** the client runs the CLI
- **THEN** the child has no stdin and 30 seconds

### Requirement: Layout of the forge client
The forge client SHALL keep the forge kind, the remote parser, the detection and
the choice of the client for a repository apart from GitHub's own CLI calls,
which are behind the one variant that the client matches today.

#### Scenario: A GitHub repository
- **WHEN** the client is chosen for a GitHub repository
- **THEN** its calls are GitHub's own CLI calls

### Requirement: Addition of a later forge
A later forge SHALL add its own part beside GitHub's and a new variant, not a
rewrite of this layout.

#### Scenario: A second forge
- **WHEN** a second forge is added
- **THEN** it is a new part and a new variant beside GitHub's

### Requirement: Forge detection route
`POST /v1/forge/detect` SHALL read a checkout's remote the same way registration
does, without registering or writing anything: `{path}` in; `kind`, `host`,
`owner`, `name` and `remote` out, or null where the checkout has no usable
remote.

```
The desktop create form probes this ahead of registering, since nothing is
detected server-side before the daemon has opened the checkout for real (see
"Times of the detection").
```

#### Scenario: A forge detected
- **WHEN** the route is called for a checkout with a forge remote
- **THEN** it answers the forge and registers nothing

#### Scenario: No usable remote
- **WHEN** the route is called for a checkout with no usable remote
- **THEN** it answers null

### Requirement: Path of the detection route
The `path` SHALL be absolute and an existing git work tree; either failure is
refused with 400.

#### Scenario: A bad path
- **WHEN** the path is relative or is not a git work tree
- **THEN** the answer is 400

### Requirement: Forge flag of the repo commands
`ariadne repo add` and `ariadne repo update` SHALL take `--forge on|off`
(`command-line-interface`).

#### Scenario: The forge flag
- **WHEN** `repo add` or `repo update` runs with `--forge`
- **THEN** the flag is taken

### Requirement: No review pin flags
These commands SHALL have no `--review-model`, `--review-effort` or
`--babysit-model`: every review's pin is asked for directly on its own request
(see "Manual start of each review").

#### Scenario: A review pin flag
- **WHEN** `repo add` or `repo update` runs with `--review-model` or
  `--review-effort`
- **THEN** the flag is unknown and is rejected

### Requirement: No forge flag
A command with no forge flag SHALL send no `forge`.

#### Scenario: No flag
- **WHEN** `repo add` runs with no forge flag
- **THEN** the request has no `forge`

### Requirement: FORGE column of the repository list
`ariadne repo ls` SHALL have a FORGE column: `<kind> <owner>/<name> on|off`, for
example `github acme/widgets on`, or `-`.

#### Scenario: The list
- **WHEN** `ariadne repo ls` runs
- **THEN** it shows the FORGE column

### Requirement: Forge block of a repository
`ariadne repo inspect` SHALL print the forge block: `forge`, `forge remote` (the
remote and the host) and `forge login`.

#### Scenario: An inspect
- **WHEN** `ariadne repo inspect` runs on a repository with a login
- **THEN** it prints the forge block with the login

### Requirement: Columns of the repositories table
The repositories table SHALL have the columns Repository, Forge, Setup, Hosts,
Description and the row actions.

#### Scenario: The list of repositories
- **WHEN** the repositories page is shown
- **THEN** it lists what the daemon holds, and says so where a description is
  missing

### Requirement: Repository column
Repository SHALL be the path with its copy control, over the base branch as muted
text with a branch icon and no copy control.

#### Scenario: A row
- **WHEN** a repository row is shown
- **THEN** the base branch is text under the path

### Requirement: Forge column
Forge SHALL be `owner/name` as text, over one pill for the kind, with `· off`
where the integration is disabled, and the webhook pill (`webhooks-and-tunnel`);
a repository with no forge shows `none`.

#### Scenario: A forge remote
- **WHEN** a repository has a forge remote
- **THEN** one cell shows the forge, whether it is enabled, and its webhook

### Requirement: Setup column
Setup SHALL have two labelled rows: Workflow, a pill that links to the page of
the workflow with no copy control, over Permissions, a pill for the permission
mode.

#### Scenario: The two pills
- **WHEN** a repository row is shown
- **THEN** the workflow and the permission mode are two labelled pills

#### Scenario: Each permission mode
- **WHEN** a repository has a permission mode
- **THEN** the mode shows as a pill

#### Scenario: A workflow pill
- **WHEN** a workflow pill is clicked
- **THEN** its workflow opens

### Requirement: Hosts column and pills
The Hosts column SHALL follow "Hosts column of the repositories table" in
`desktop-app`, and the look of the pills and the fold follow "Name of a fact
pill of a repository" in `desktop-app`.

#### Scenario: Named hosts
- **WHEN** the table has named hosts
- **THEN** the Hosts column shows them as "Hosts column of the repositories
  table" in `desktop-app` states

### Requirement: Forge switch of a registered repository
The repository dialog SHALL show one switch, "GitHub integration", while editing
a repository with a forge row, described by the detected `host/owner/name`, the
CLI it goes through, and the login.

#### Scenario: An edit of a forge repository
- **WHEN** the dialog edits a repository with a forge row
- **THEN** it shows the switch with the remote, the CLI and the login

### Requirement: Forge switch of a new repository
While registering, the dialog SHALL show that switch for a path that the
detection route finds a forge for, off by default since nothing is enabled yet.

#### Scenario: A path with a forge
- **WHEN** a path with a forge is entered
- **THEN** the switch shows, off

### Requirement: Times of the path probe
That probe SHALL fire off the path field losing focus and off typing settling
there.

#### Scenario: A typed path
- **WHEN** typing in the path field settles, or the field loses focus
- **THEN** the dialog probes the path

### Requirement: No forge switch
A repository with no row, a path with no forge remote, and a path not yet probed
SHALL show no switch.

#### Scenario: A path with no forge
- **WHEN** a path with no forge is entered
- **THEN** there is no switch

### Requirement: Forge field of an edit
The dialog SHALL send `forge.enabled` on an edit only when the switch moved.

#### Scenario: An unmoved switch
- **WHEN** an edit is saved and the switch did not move
- **THEN** the request has no `forge.enabled`

### Requirement: Forge field of a registration
The dialog SHALL send `forge.enabled` on a registration only when the probe found
a forge.

#### Scenario: A switch turned on
- **WHEN** the switch is turned on and the repository is registered
- **THEN** the create request sends the forge enabled

#### Scenario: No forge found
- **WHEN** the probe found no forge
- **THEN** the create request sends no `forge`

### Requirement: Refused enable in the dialog
A refusal to enable SHALL land on the switch in the daemon's words, on an edit
and on a registration.

#### Scenario: A refused enable
- **WHEN** the daemon refuses an enable
- **THEN** the switch shows the daemon's message

### Requirement: Reset of the switch on a new answer
A later probe that answers differently than the one last settled, such as for a
changed path or one that turned relative or unreadable, SHALL reset a switch the
person left on.

#### Scenario: A path with no forge
- **WHEN** a re-probed path has no forge
- **THEN** the switch is reset

#### Scenario: A relative path
- **WHEN** the path turns relative after a forge was detected
- **THEN** the switch is reset

### Requirement: Switch kept on the same answer
A probe that only repeats the same answer, such as the blur that a click on the
switch fires, SHALL leave the switch exactly as the person just set it.

#### Scenario: A redundant probe
- **WHEN** the same path is probed again
- **THEN** the switch stays on and is sent enabled

### Requirement: Forge of a task's repository
A read of the repository of a task SHALL give the same `forge` as each other
read of that repository.

#### Scenario: A task in a forge repository
- **GIVEN** a task in a repository with a `forge`
- **WHEN** a client reads the repository that the `repo_id` of the task names
- **THEN** it has the same `forge`
