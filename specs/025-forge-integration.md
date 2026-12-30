---
id: forge-integration
status: current
updated: 2026-12-31
areas: [core, api, store, daemon, cli, ui]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-daemon/tests/it/forge_integration.rs
  - crates/ariadne-daemon/src/forge/mod.rs
  - crates/ariadne-daemon/src/config.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-cli/src/commands/repo.rs
  - ui/src/features/repositories/repository-form-dialog.test.tsx
  - ui/src/features/repositories/repositories-page.test.tsx
---

# Forge integration

Which forge a repository's remote is on, and whether Ariadne works with it.
The daemon reads the forge off the checkout's remote. The user enables the
integration; every review of a request starts manually, on a pin asked
directly on its own row (029), never on a repository setting. Ariadne
speaks to the forge only through its own CLI, `gh`.

Ariadne supports GitHub alone today. `ForgeKind` and `ForgeClient` stay
enums of one variant rather than a hardcoded type or an open string, so
that a later forge is added as a new variant every match arm must answer
for, not a string a caller could mistype (`ariadne-core`'s `ForgeKind` doc
comment). Everything below that reads "GitHub" or "`gh`" is this release's
one forge, not a ceiling on the next.

## Scope

In: the detection of the remote, the `forge_integrations` row, the switch,
the forge CLI client, the `gh_bin` key, and the
command-line and desktop surfaces over them.

Out: what a repository is (002), how a task ends and the forge it publishes
to (005), how a pin is checked (011), the command tree as a whole (014), and
the desktop app as a whole (015).

## Behavior

1. A repository has at most one forge row, in the table
   `forge_integrations`, keyed by `repository_id`. The row holds `kind`
   (`github`), `host`, `owner`, `name`, `remote`, `enabled`,
   `login`, `detected_at` and `updated_at`. There is no pin of any kind on
   this row: the current task-column agent keeps its request under the
   workflow rule in [030](030-workflows.md), and a review's pin lives on the
   pull request's own row, asked for directly (029). `host`, `owner` and
   `name` are stored lower-cased. A repository with no usable remote has no
   row. Deleting the repository deletes its row.
   Hook metadata and the nested DTO block follow [027](027-webhooks-and-tunnel.md).
1a. `0001_init.sql`'s `kind` column is `CHECK (kind IN ('github'))`: this
   release allows only the one value its own `ForgeClient` can speak to,
   narrower than an earlier release's constraint, which also allowed a
   second forge kind this release no longer builds a client for. Narrowing
   it in place, on the migration itself, is 016 rule 9's one named
   exception to a shipped migration's immutability; what a database that
   ran the earlier, wider-checked `0001_init.sql` fails with at open, and
   why, is that same rule's to say.
2. The remote is `origin`. Where there is no `origin` and the checkout has
   exactly one remote, that remote stands in. Any other checkout has no
   usable remote.
3. The daemon reads the URL Git fetches from, as the checkout configures it:
   the first of `git config --get-all remote.<remote>.url`, before any
   `insteadOf` rewrite of the machine. A rewrite to a mirror keeps the forge
   (037, rule 119). It reads the
   SSH form (`git@host:owner/name`, `ssh://git@host[:port]/owner/name`) and
   the HTTPS form (`https://host/owner/name`), with or without `.git` and a
   trailing slash. The last path segment is `name`; the segments before it
   are `owner` whole, so a nested group path such as `group/sub` still
   parses as one owner — a forge that nests repositories under a group
   path this way would parse here too, even though GitHub does not use one
   today. A local path or a `file://` URL names no forge.
4. Host `github.com` is `github`. Another
   host is `github` when `gh auth status --hostname <host>` exits 0, else the
   repository has no forge.
5. The daemon detects the forge at registration, on every
   `PUT /v1/repositories/{id}`, and once for every repository at daemon
   start, off the request path. A detection writes only what changed: a row
   for a remote that appeared, none for one that went away, and the new
   remote for one that moved. A remote that now names another forge
   repository disables the row and clears its login: the sign-in and rule 9
   were checked against the old one.
6. Every write of the row publishes `repository_updated`, carrying the
   repository with its forge (012). There is no event kind of its own.
7. `RepositoryDto.forge` is a `ForgeDto` — `kind`, `host`, `owner`, `name`,
   `remote`, `enabled`, `login` — or null where the repository has no row.
   Goals carry their repositories with the same `forge`.
8. `CreateRepositoryRequest` and `UpdateRepositoryRequest` take `forge`, a
   `ForgeUpdate` of `enabled` alone. An absent field is unchanged; an
   unknown one, `review_model`, `review_effort` and `babysit_model` among
   them, is refused with 422. A forge change on a repository with no row is
   refused with 409 `forge_unavailable`. A refusal writes nothing. The
   repository write and the forge write are one store transaction, and the
   request publishes one event after the commit.
9. Enabling runs `auth status --hostname <host>` of the CLI of the kind. A
   CLI that is not installed, or not signed in to the host, refuses the
   enable with 409 `forge_unauthenticated` and the probe's own message. On
   success the daemon stores the login: `gh api user --jq .login --hostname
   <host>`.
   Disabling clears the login. One forge repository is
   enabled on one repository row at a time. The same checkout can be
   registered once per base branch (002), so an enable on a second row that
   shares `host`, `owner` and `name` with an enabled row is refused with 409.
   The message names the first row. The daemon checks this before the
   probe. A partial unique index enforces it again inside the transaction of
   rule 8, so of two enables at once one is refused and changes nothing: no
   repository field, and no row on a registration.
10. `gh_bin` is a key of `<home>/config.toml`, listed by
    `ariadned --help`. It is a path taken as it stands, or a bare name
    looked up on the daemon's own `PATH`. `None` is `gh` on that `PATH`. The client runs the CLI as a child process
    with no stdin, and gives it 30 seconds.
11. The forge client is `crates/ariadne-daemon/src/forge/`: `mod.rs` holds
    `ForgeKind`, the `Remote` parser, the detection and
    `ForgeClient::for_repository`; `github/` holds GitHub's own CLI calls,
    behind the one variant `ForgeClient::Github` matches today. A later
    forge adds a sibling directory and a new variant beside it, not a
    rewrite of this layout.
12. `POST /v1/forge/detect` reads a checkout's remote the same way
    registration does, without registering or writing anything: `{path}` in,
    a `ForgeDetectionDto` (`kind`, `host`, `owner`, `name`, `remote`) out, or
    null where the checkout has no usable remote. `path` must be absolute and
    an existing git work tree; either failure is refused with 400. This is
    what the desktop create form probes ahead of registering, since nothing
    is detected server-side before the daemon has opened the checkout for
    real (rule 5).

## Command line

13. `ariadne repo add` and `ariadne repo update` take `--forge on|off`
    (014). There is no `--review-model`, `--review-effort` or
    `--babysit-model`: every review's pin is asked for directly on its own
    request, never on the repository (029). No forge flag sends no `forge`.
14. `ariadne repo ls` has a FORGE column: `<kind> <owner>/<name> on|off`, for
    example `github acme/widgets on`, or `-`. `ariadne repo inspect` prints
    the forge block: `forge`, `forge remote` (the remote and the host) and
    `forge login`.

## Desktop

15. The repositories table has the columns Repository, Forge, Setup, Hosts,
    Description and the row actions. Repository is the path with its copy
    control, over the base branch as muted text with a branch icon and no copy
    control. Forge is `owner/name` as text, over one pill for the kind, with
    `· off` where the integration is disabled, and the webhook pill (027); a
    repository with no forge shows `none`. Setup has two labelled rows: Workflow,
    a pill that links to the page of the workflow with no copy control, over
    Permissions, a pill for the permission mode. 015 holds Hosts (rule 67), and
    the look of the pills and the fold (rule 67a)
    (`ui/src/features/repositories/repositories-page.test.tsx::lists what the daemon holds, and says so where a description is missing`,
    `::shows the forge each remote is on, whether it is enabled, and its webhook in one cell`,
    `::shows the base branch as text under the path, and the workflow and the permission mode as two labelled pills`,
    `::shows the permission mode %s as a pill`,
    `::shows each repository workflow and opens its workflow`).
16. The repository dialog shows one switch, "GitHub integration": while
    editing, for a repository with a forge row, described
    by the detected `host/owner/name`, the CLI it goes through, and the
    login; while registering, for a path rule 12's probe finds one for,
    fired off the path field losing focus and off typing settling there,
    off by default since nothing is enabled yet. A repository with no row, a
    path with no forge remote, and a path not yet probed show no
    switch. The dialog sends `forge.enabled` on an edit only when the switch
    moved, and on a registration only when the probe found a forge; a
    refusal to enable lands on the switch in the daemon's words, either way.
    A later probe that answers differently than the one last settled — a
    changed path, or one that turned relative or unreadable — resets a
    switch the person left on; one that only repeats the same answer, the
    way the switch's own click blurs the path field a second time, leaves
    it exactly as they just set it.

## Acceptance criteria

- A repository with an `origin` on github.com registers with `kind = github`,
  and `owner` and `name` parsed from the SSH and the HTTPS form, with and
  without `.git` and a trailing slash
  (`forge_integration.rs::a_github_origin_registers_with_owner_and_name_from_every_url_form`,
  `forge/mod.rs::tests::a_remote_url_is_read_in_its_ssh_and_https_forms`).
- A checkout with no remote has `forge = null`, and a forge change there is
  refused with `forge_unavailable`
  (`forge_integration.rs::a_checkout_with_no_remote_has_no_forge`). The
  only remote stands in for a missing `origin`, and two remotes with
  neither named `origin` name no forge
  (`forge_integration.rs::the_only_remote_stands_in_for_a_missing_origin`).
- A Git `insteadOf` rewrite of a checkout's URL to a mirror keeps its forge,
  also through each later edit
  (`host_sync.rs::a_checkout_whose_git_rewrites_its_url_to_a_mirror_keeps_its_forge`).
- A remote with several URLs is read from its first
  (`forge_integration.rs::a_remote_with_several_urls_is_read_from_the_first`).
- Another host is GitHub Enterprise where `gh` is signed in to it, and an
  unknown host `gh` is not signed in to has no forge
  (`forge_integration.rs::another_host_is_github_enterprise_where_gh_is_signed_in_to_it`,
  `::an_unknown_host_gh_is_not_signed_in_to_has_no_forge`).
- Enabling with the stub's `auth status` at exit 1 is refused with 409 and
  the probe's message. With exit 0, the stub's login is stored and one
  `repository_updated` carries `forge.enabled = true` and `forge.login`
  (`forge_integration.rs::enabling_needs_the_cli_signed_in_and_stores_its_login`).
- The same checkout on two base branches enables the integration on one row.
  The second is refused with 409 that names the first, and disabling the
  first lets the second enable
  (`forge_integration.rs::one_forge_repository_is_enabled_on_one_repository_row_at_a_time`,
  `store.rs::one_forge_repository_is_enabled_on_one_row`). Of two enables at
  once, the refused one changes no field of its repository
  (`forge_integration.rs::concurrent_enables_on_two_rows_leave_the_loser_unchanged`),
  and a refused registration leaves no repository row
  (`::concurrent_registrations_that_enable_leave_no_repository_for_the_loser`).
- The row is read with its repository, lower-cased, and goes with it
  (`store.rs::a_forge_integration_is_read_with_its_repository_and_goes_with_it`).
- A changed remote URL is detected on the next edit and at daemon start, and
  a remote that went away leaves no forge
  (`forge_integration.rs::a_changed_remote_is_detected_on_the_next_edit_and_at_daemon_start`).
- `gh_bin` is read from `config.toml`
  (`config.rs::tests::the_forge_cli_key_is_read`).
- `0001_init.sql`'s `kind` CHECK accepts `github` and refuses any other kind
  at the database itself
  (`store.rs::the_forge_integrations_kind_check_accepts_github_and_rejects_other_kinds`).
  A database carrying an earlier, wider-checked migration's checksum for
  version 1 is refused with the pre-squash message naming the file to
  delete
  (`store.rs::a_database_on_the_old_chain_is_refused_with_the_pre_squash_message`).
- `repo add` and `repo update` take `--forge` and reject `--review-model`
  and `--review-effort` as unknown flags
  (`repo.rs::tests::repo_add_and_update_take_the_forge_flag_and_reject_the_review_pin_flags`),
  `repo ls` shows the FORGE column (`::repo_ls_shows_the_forge_column`), and
  `repo inspect` prints the forge block with the login
  (`::repo_inspect_prints_the_forge_block_with_the_login`).
- The repositories table shows the Forge column
  (`ui/src/features/repositories/repositories-page.test.tsx::shows the forge each remote is on, whether it is enabled, and its webhook in one cell`).
- `POST /v1/forge/detect` answers a detected forge without registering
  anything, null for a checkout with no usable remote, and 400 for a
  relative path or one that is not a git work tree
  (`forge_integration.rs::detect_reads_the_forge_without_registering`,
  `::detect_answers_null_for_a_checkout_with_no_forge_remote`,
  `::detect_refuses_a_relative_or_non_git_path`).
- The create form shows the switch, off, once a probed path answers with a
  forge, shows none for a path with no forge, and sends `forge.enabled` on
  register only once the switch was turned on
  (`ui/src/features/repositories/repository-form-dialog.test.tsx::shows the
  forge switch, off, once a path with a forge is entered`, `::shows no forge
  switch for a path with no forge`, `::sends forge enabled in the create
  request once the switch is turned on`). A re-probed path that answers
  differently, or turns relative, resets a switch left on rather than
  keeping it; a re-probed path that answers the same — the blur a click on
  the switch itself fires — leaves it exactly as just set
  (`::resets the switch once a re-probed path has no forge`, `::resets the switch once the path turns relative after a
  forge was detected`, `::keeps the switch on through a redundant probe of
  the same path, and sends it enabled`).

## Sources

`crates/ariadne-store/migrations/0001_init.sql`,
`crates/ariadne-store/src/forge.rs`, `crates/ariadne-daemon/src/forge/`,
`crates/ariadne-daemon/src/http/repositories.rs`,
`crates/ariadne-daemon/src/http/forge.rs`,
`crates/ariadne-daemon/tests/it/common/forge.rs`,
`crates/ariadne-cli/src/commands/repo.rs`,
`ui/src/features/repositories/repository-form-dialog.tsx`,
`ui/src/features/repositories/forge.ts`.
