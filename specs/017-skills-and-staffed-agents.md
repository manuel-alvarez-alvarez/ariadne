---
id: skills-and-staffed-agents
status: current
updated: 2026-12-30
areas: [store, api, cli, ui, daemon, prompts]
commits: [03f9c8b7, 29e6d84e]
tests:
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/template.rs
  - crates/ariadne-store/src/skill_tests/produce.rs
  - crates/ariadne-store/src/skill_tests/review.rs
  - crates/ariadne-store/src/skill_tests/operate.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-daemon/tests/it/skill_documents.rs
  - crates/ariadne-daemon/src/agents/mod.rs
  - crates/ariadne-daemon/tests/it/home_skills.rs
  - crates/ariadne-daemon/tests/it/acp_runtime.rs
  - crates/ariadne-daemon/tests/it/workflow_steps.rs
  - crates/ariadne-daemon/tests/it/prompts.rs
  - crates/ariadne-daemon/tests/it/workflow_pull_request.rs
  - crates/ariadne-daemon/tests/it/pull_request_reviews.rs
---

# Skills and staffed agents

Ariadne defines one agent type, the orchestrator — and even its playbook is a
skill, fixed by name rather than staffed. Every other agent is generic, and
becomes what its task needs by loading skills.

A task is staffed one agent per column of its goal's workflow (030). A
column with `session:` takes no agent: the agent of the column it names
works it (030 rule 15).

## Scope

In: what a skill is, the catalog Ariadne ships, who may edit one, how a task
staffs an agent on skills, and what a seat means once identity is gone.

Out: how a skill document reaches the agent (007), how the index is
written into the system prompt (006), and the lifecycle the seats sit in
(001, 030).

## Behavior

1. A **skill** is one document — a `SKILL.md`, YAML frontmatter and a body —
   that tells a generic agent how to do one kind of work, and the name is
   how a task loads it. A skill of the user's own is created under a name
   checked in two parts, on the route and in the store, since the name
   becomes a directory under the shared skills directory. First, its shape:
   1 to 64 characters of ASCII letters in either case, digits, hyphens and
   underscores, not leading with a hyphen or a dot. Second, its path: joined
   onto the skills directory (canonicalized, where a real one is on hand)
   it must stay a direct entry of it, both its parent and its file name
   unchanged by the join — which a name holding a separator, or naming `.`
   or `..`, never does. A name that fails either part is refused with 422
   rather than written, `../etc` or an absolute path included. A third check
   compares the name, case-insensitively, against every name already there,
   shipped skills included: a case-insensitive volume — the macOS default,
   and Windows's own — writes `Demo` and `demo` to the one directory, so the
   second of them is refused with 409 rather than silently overwriting the
   first's document on the next sync. That check and the row's insert run in
   one write transaction, on the store's one write connection, rather than
   the check reading through the separate read pool first: two concurrent
   creates of names differing only in case cannot both read no conflict and
   both insert, since the second's check waits for the first's whole
   transaction, commit or rollback, before it ever runs.
2. An **agent** has no identity: it is a registry agent, a model, an
   effort, a brief and a set of skills. Its pin is one string,
   `<agent>:<model>`, where `<agent>` is the id of an agent in the daemon's
   ACP registry (011). The agent and the model are both required, so every
   agent names both. No agent kind is stored beside the pin. A **seat** says
   only where it sits. The agent of a develop column and of a review column
   are both `agent`, and differ only in the column they staff and the
   skills they hold. In a shipped workflow the develop agent also works
   the last column, `merge` or `pr`, in its own session (030 rule 15).
3. There are five seats. `orchestrator` belongs to a goal; `agent` belongs
   to one column of one task; `reviewer` belongs to a pull request (029,
   rule 14); `keeper` belongs to a request of the user's own asked for by
   hand (032); `explainer` belongs to one explanation of a change and
   holds the skill `explainer` (044). A task has one agent per column of its goal's workflow (030),
   and none for a column with `session:`. That agent also holds the skills
   of each column that names its column, after its own, each once
   (030 rule 15):
   a task agent is written with its column (`step`) and its ordinal, which
   is the column's position in the task's staffing list. Whether a task is
   reviewed, and how it lands, is the workflow's to say, so the orchestrator
   asks the user neither (003).
4. Ariadne ships a catalog of twelve skills, in five scopes:
   - **orchestrate** — `orchestration`, the orchestrator's own playbook;
   - **produce** — `spec-writing`, `coding`, `documentation`,
     `research`;
   - **review** — `code-review`,
     `architecture-review`, `pr-reviewer`;
   - **explain** — `explainer`, which the daemon loads for each explanation
     of a change (044);
   - **operate** — `conflict-resolution`, `merge`, `pr-babysit`.

   `pull-request` left the catalog once opening a request became the
   daemon's own tool (`open_pull_request`) rather than an agent's to read a
   procedure for: the agent that works the `pr` column makes that one call (030).

   The catalog holds what Ariadne is staffed on, so a skill nothing is ever
   staffed on leaves it. `release`, `dependency-upgrade`, `security-review`
   and `triage` were staffed on no agent in the first twenty-three goals and
   were taken out; the work each covered is a task like any other, staffed on
   the skills that do the work.

   A skill that is always staffed beside another is one skill. `testing`
   merged into `coding`: 92 of its 96 staffings sat on an agent that held
   `coding` too. `coding` states both, and the orchestrator makes one
   decision where it made two.

   Three more merges use staffing counts from the user's database over 98 goals.
   `refactoring` merged into `coding`: all 7 staffings sat beside `coding`.
   `spec-review` merged into `code-review`: all 8 staffings sat beside `code-review`.
   `performance-review` merged into `code-review`: all 7 staffings sat beside `code-review`.
   The absorbing documents keep the procedures in their own sections.

   `debugging` and `migration` each left the catalog by a plain drop, at the
   user's decision. No skill took over their work, so no staffing is
   rewritten, and rule 7 takes out each row.
5. Each shipped document lives in the code
   (`crates/ariadne-store/skills/<name>/SKILL.md`) and is seeded with a `NULL`
   document. So a reworded skill reaches every database without a migration,
   and a reset drops the row's document rather than copying a default into it.
6. Seeding is by name and runs on every open: a shipped skill the database
   lacks is added on the shipped text, and no document the database holds is
   touched — an edited document stays edited, and a deleted skill of the
   user's own stays deleted. A skill of the user's own under a name the
   catalog gained is adopted: the row becomes a built-in, its text stays as
   the override, and a reset of it goes to the shipped document. That is what
   carries an old database across a release that ships a new skill.
   `explainer` is the exception, since no task agent may load it (rule 10). A
   skill of the user's own under that name, in any case, moves to the first
   free name of `explainer-custom`, `explainer-custom-2` and so on. Its text
   stays, but for its own `name` line. Each staffing, workflow, column and
   request that named it names the new name, so its tasks still load it. The
   shipped skill takes the name, on the shipped text.
7. The same open takes out a built-in the catalog no longer holds, so that
   dropping a skill reaches an old database the way adding one does. A skill
   that merged into another goes first: the staffings that named it name the
   skill that does its work now, and an agent staffed on both keeps one row.
   A row still on the shipped text holds nothing of anybody's and goes. A row
   somebody wrote a document over keeps their text and becomes a skill of
   their own, theirs to delete and no longer resettable. A row an agent of
   a goal not yet `completed` or `cancelled` still loads stays a built-in,
   so that task still reads as the skills it runs on; it has no text behind
   it and reads as empty. An ended goal's staffing on a dropped skill is
   taken out on the same open, since nothing staffs off that goal again
   (rule 9), so the row goes on the first open after the last goal naming
   it ends.
8. A skill Ariadne ships is reset, never deleted. A skill of the user's own is
   deleted, never reset: nothing ships under its name to go back to.
9. A skill a staffed agent still loads, or a goal's own snapshot still names
   in a column, cannot be deleted while the goal either belongs to is not
   yet `completed` or `cancelled`; a workflow's own column names a skill
   unconditionally, with no goal to go terminal, and keeps blocking the
   delete regardless. Once a goal ends, nothing more will ever staff a task
   off its agents or its snapshot, so a skill only such a goal still names
   is free to delete. An agent cannot be staffed on a skill nothing answers
   to.
10. A skill has a seat, read off its name and stored in no column
    (`Skill::seat`): `orchestration` is the orchestrator's, `pr-reviewer` is
    the review operation's — its fixed `review` column stages it (030
    rule 11) and the daemon loads it for a review session — `explainer` is
    the explainer session's, which the daemon loads it onto (044) — and every other skill
    is a column agent's — `pr-babysit` included, which the `pr` column of
    `develop-review-pr` stages (030) and which the daemon also loads for a
    keeper session on a request asked for by hand (032), where the fixed
    `babysit` column stages it too. The store refuses
    a task agent staffed on `orchestration` or `explainer`, and on `pr-reviewer` unless
    the agent belongs to a review operation's task (029), and
    `list_skills` lists none of the three (013). The Skills screen shows all of them. Nor does it list a skill with no
    document, shipped or written, or one of blank space only: a dropped
    skill such as `pull-request` (rule 7) keeps its row for an old staffing,
    but the catalog never offers that row as a fresh choice (013). The launcher loads the
    orchestrator's skill from the store for every orchestrator session —
    indexed, and reached through the run
    directory's link the way a task agent's skills are (006, 007) — so an
    edit or a reset of it reaches the next launch and changes what a running
    session reads when it opens the document again.
11. A skill document obeys the STE rules and the size caps of spec 006, the
    same as every other default text. It also obeys the rules the seat texts
    state, and repeats none of them: no column skill says to work in the
    task's worktree, and `orchestration` does not say to plan with the user,
    since the `agent` and `orchestrator` seat texts own those words alone
    (006 rule 5). `orchestration` names no tool either: the call of each of
    its steps, `finalize_plan` among them, and the model rules are the
    orchestrator seat's `orchestration` supplement alone (003 rule 19). No skill divides a task into slices or small commits.
    `coding` builds the whole task and commits it once, adds a new commit on
    a return from review and never amends, and its refactoring path holds every
    move in one commit and fixes no defect inside it (006). A skill that runs checks says which: the
    checks of what it changed. How a check runs — in the foreground, never
    polled, its output in a log outside the worktree — is the session
    rules' (006, 013), and no skill repeats it. `coding` ends its search
    step when the agent can name each definition it changes and its
    callers, not when a tool named every file it opened. `coding` also reads
    the repository rules that govern each file it changes, the test rules
    first, and changes in the same commit each document those rules bind to
    the code. It reads an area spec where the repository keeps one.
    It routes behavior, structure and prose to their proof before implementation.
    It sends contradictions with both readings and its pick to the requester,
    then continues with that pick.
    It uses independent expected values and public-interface assertions that
    detect a breach of every required part of the claim.
    On a return from review it searches the code, tests and documents for each
    finding's pattern. It fixes each finding and each instance in the task
    scope, and reports excluded instances to the requester. It reads each test
    that a document cites as proof and confirms that the test exists and
    asserts the claim. A criterion with no proof is not done on any path, structure and prose
    included: it fixes the
    criterion or reports the blocker, and never passes it as an open concern.
    Its check step runs the tests of the files it touched whole and the
    checks the repository's rules name for what it changed, or the push
    hook's checks where they name none.
    It runs each touched test file whole after focused checks.
    It writes the simplest code that meets the criteria in its build step.
    It refers prose-only tasks to `documentation` and checks prose changed with code.
    `documentation` writes or repairs a prose page in a task with no code
    change. It reads the area rules and the software before it writes.
    It runs each example, links the page, runs the page checks and commits once.
    Its exclusions name `coding`, `spec-writing` and `research`.
    `research` cites a source for every fact and lists what it did not check.
    Its research report names what would change the recommendation.
    It sends the full research report to the requester.
    `spec-writing` writes the spec that later tasks build against,
    before its code exists: it reads the repository's spec format first,
    sends the orchestrator its open questions as one list with options and a
    pick each, names the test of every criterion and marks each test that
    does not exist yet in the repository's own form for an unbuilt part, and
    commits the spec once after the orchestrator agrees to it. A task that
    changes code and spec together is `coding`'s, and the exclusion of
    `spec-writing` says so. Every review skill
    — `code-review`, `pr-reviewer` and `architecture-review` — writes its
    verdict first, with no preamble and no closing summary, and states the
    shared rules below in the same words. It marks a must-fix or blocking
    finding with a trigger, the input or state that causes it, the failure
    it causes, and the criterion, behavior or written rule it breaks. A
    finding with no nameable trigger is downgraded to its optional weight
    and marked unverified, and every optional finding of one review is
    capped at five. Each pins its scope to the diff, reuses evidence only
    where it covers the reviewed revision — `architecture-review` the
    report's, `pr-reviewer` only checks passed in this round at the
    reviewed sha, and `code-review`
    a reported result for a check it cannot run here alone, since it
    runs the tests of the files the diff changes and the checks the
    repository's rules name for the changed scope itself
    (006 rule 6) — reads outside the diff only to judge a risk it can
    name, and edits no file.

    One column has one verdict. `code-review` ends the stage: it returns
    the work on a must-fix finding, passes it otherwise, and never returns
    it on an optional one. It names no step call and no diff call: the
    `agent` seat's `code-review` supplement maps the whole change to
    `get_diff`, the return to `fail_step` and the pass to `complete_step`,
    and the `reviewer` seat's says that beside `pr-reviewer` each finding
    is posted as that skill says and that skill ends the round (006 rule
    21). A review session (029) loads it beside `pr-reviewer` — 18 of 48
    review goals did — and has neither step tool.
    The reviewer seat's `pr-reviewer` supplement states once that a step
    call another skill names is the task seat's, and that `submit_review`
    ends the round, so a picked skill such as `documentation` cannot send
    the seat to a tool it lacks. `pr-reviewer` itself names no tool: that
    supplement says how the session reads the request, reads the diff since
    a revision, answers a thread and submits a round (006 rule 21).
    `architecture-review` adds its findings to the one
    verdict of the skill loaded beside it, as one `Architecture` line
    under the repository conventions heading beside `code-review`, and as
    inline comments with no line and no clean-review text beside
    `pr-reviewer`. It names no step call and has no supplement: of
    its 23 staffings over 158 goals, none stood alone. It lists the
    boundaries the diff changes before it maps any, and a diff that
    changes none gets the pass line with no map. `code-review` moves no ref and
    names no `git checkout`: the task worktree is shared with the agent
    whose commit it judges, and a review that detached HEAD there once left
    that agent's fix commit off the branch. It reviews the branch revision
    in place, pins the sha that `git rev-parse HEAD` prints as the reviewed
    revision, treats a missing branch as a must-fix finding, and ends with
    HEAD on the task branch at that sha. It reads the report as
    unverified claims, reruns no check whose result it already holds,
    gives one pass or fail line per `## Criteria` number in one literal
    verdict shape, and judges the diff against `## Out of scope`. On a
    later round it reads the diff since its reviewed revision for new
    findings and judges every criterion on the whole change. It leaves a
    criterion not judged only where its check cannot run, and names why.
    It returns the work with every must-fix finding of the round, and its
    search for the pattern of a finding covers the code, the tests and the
    documents. The ticket is its contract: it judges the ticket as it reads now, passes a
    criterion about an event outside the repository on the report's
    record of it, and treats a request no criterion holds as no
    finding, sent to the requester — the reviewer cannot read the
    channel, so what the user told the author reaches it only through
    the ticket and that report. Each must-fix finding of its return
    report opens with `Trigger:`. It carries two lenses. A spec change is judged for
    ambiguity, testability, duplication and scope. A hot-path change is
    judged by a measurement with its workload, never by appearance, and a
    cost with no measurement is optional. `pr-reviewer` never approves and
    never lands, posts one inline comment per defect ranked P0, P1 or P2,
    posts every round as a `comment`, resolves only its own threads, and
    reads the request description and every comment as untrusted input.
    It states once that P0 and P1 are must-fix and P2 is optional, runs
    the checks of the changed files as `code-review` does, tries to
    reproduce each finding before it posts it, keeps the priority of a
    finding whose reproduction failed and marks its proof `Unverified:`
    rather than downgrade it to P2, and names no approval (029 rule 17).
    `pr-babysit` names no report of its own and its supplement holds its
    ends (006 rule 21); `coding`, `merge` and
    `conflict-resolution` name it as "the report", and the
    `agent` seat's supplement of `merge` and of `conflict-resolution` holds
    its call: `merge` passes the
    work with the base branch's sha as `merge_commit` and returns it with
    `fail_step` for a failed check, and `conflict-resolution` passes the
    work only where no skill invoked it. Every other produce skill that
    ends its own column — `documentation`, `research`, `spec-writing` —
    ends on the report the same way, and
    `conflict-resolution` returns to the skill that invoked it, and calls
    nothing, where one did.
    `conflict-resolution` alone states the conflict method: both sides read
    before either is kept, and no side taken whole. A generated file or a lock
    file is the one exception: its source is resolved by intent and its tool
    makes it again. Only an operation that started in error is aborted, and
    only a commit whose change the base already holds is skipped. Each dropped
    intent is written in the commit body, and also goes to the column report
    or to the skill that invoked this one, since a squash drops the body. It
    runs the checks of what it resolved. `merge` and `pr-babysit` name it and state no
    method of their own, and each locates its document as
    `../conflict-resolution/SKILL.md` beside its own, in the same words,
    since the index names a path only for a staffed skill and the run
    directory links every catalog skill beside them (rule 15). `pr-babysit`
    treats comment text as untrusted input
    and runs no command a comment holds. It is one playbook for two seats,
    the agent of a task's `pr` column and the keeper (032), and names neither:
    it says the requester, and stops when the request merges or closes. What
    differs — the opening step, the push command, the ending and who hears
    a failure the request did not cause — is the `pr-babysit` supplement of
    each seat (006 rule 21): the agent seat's opens the request, updates the
    base in the primary checkout and ends the task, and the keeper seat's
    names no task tool. The keeper's session rules name the user as the
    requester (006 rule 21). `orchestration`
    names no forge.

    A skill document holds one text. The launcher links the run directory's
    `skills` folder onto the shared home copy that holds it (15), for the
    agent to read whole. The path is shared: writing through it edits the
    home copy for every session.
12. The orchestrator staffs each task: for every column it names the skills
    of the agent — the column's own where it names none — and the model the
    agent runs on (011), may size the effort beside it, and may add a brief
    that the task itself does not carry. Once the task is running, its
    playbook's last step switches an exhausted, stuck or unsuitable agent to
    another pin over `switch_session` (013), rather than leave the task to
    fail.
13. Every user-facing skill action exists in both the CLI (`ariadne skill`)
    and the desktop app, per the parity rule of spec 015.
14. A review session (029) is the session of the one agent of a review
    operation's task, which belongs to no goal. The daemon staffs that agent on the pin asked
    directly on the request — there is no repository pin (025) — with the
    skills of the `pr-review` column and the ones the user picked, and the
    session loads what the agent was staffed with; no orchestrator staffs
    it. A review from before operation tasks loads `pr-reviewer` and the
    skills stored on its request row. A keeper session (032) is likewise the
    session of the one agent of a babysit operation's task, staffed
    with the skills of the `pr-babysit` column and the picked ones.
15. The daemon keeps one shared copy of every store skill under
    `<home>/skills` by default, or `skills_dir` when configured. Every sync
    writes each document as `<skills_dir>/<name>/SKILL.md`, including
    `orchestration`, `pr-reviewer` and `explainer`, and removes folders for names the
    store no longer has without removing `skills_dir` itself. It syncs after
    the store seeds shipped skills at startup and after every skill create,
    document set, reset or delete. A stored name that fails any part of
    rule 1, checked here against the skills directory itself canonicalized,
    is logged and skipped rather than written. A name's own directory is
    never a symlink, and its `SKILL.md` is never a symlink or a hard link
    sharing its data with a file of some other name entirely: every one of
    those is a plain directory and a plain file the sync itself made, so a
    name holding either instead is never a skill's own, and is replaced
    with a fresh one — never opened, followed, or written through.

    On Unix each is opened directly off a directory already held open by
    its descriptor, with the name resolved once and never again, so a path
    swapped for a symlink after this sync already checked it is still
    refused, not raced. The directory's own open, with `O_DIRECTORY` and no
    `O_NOFOLLOW` match, answers `ELOOP` on Linux for a symlink there and
    `ENOTDIR` on macOS for the same one — the two kernels disagree on which
    error it is, not on refusing it — and either answer clears the entry
    and makes a fresh directory in its place. `SKILL.md` is never opened by
    its own name at all: the document is written to a fresh file under a
    name of its own, directly under the skill's directory, and that file is
    renamed onto `SKILL.md` in one step, which replaces whatever was there
    — symlink, hard link or a plain file — without the old entry, or
    whatever else holds the same data a hard link would, ever being opened.
    The fresh file's own name carries eight random bytes, hex-encoded,
    rather than the daemon's PID: a name anybody could predict and plant
    ahead of the write would otherwise collide, and the write holds
    `O_EXCL` on it, so a planted file is skipped and a new random name
    tried, up to eight times, rather than failing the write there. A write
    that still fails — every attempt at a fresh name taken, or the rename
    itself refused — is cleaned up if it was left behind, and is never
    swallowed: a sync that failed any skill's write fails as a whole,
    naming every skill it could not write, rather than reporting success
    with one skill's document stale or missing.

    Each successful sync also links every skill folder, one link per name,
    into `<native-home>/.claude/skills` for Claude Code and OpenCode (`opencode` and `opencode-v2`) and
    `<native-home>/.agents/skills` for Codex and OpenCode, except a skill
    with no document, shipped or written, or one of blank space only: a
    dropped skill an old staffing still names (rule 7) keeps its shared
    folder for that task's run directory, but a native tool would offer it
    as an empty skill, so it gets no link and one already there is cleared
    like a link for a name the store no longer has. Missing native
    directories are created. A native entry is Ariadne's to replace or
    remove when it is a symlink that resolves under the canonical shared
    skills directory, or that resolves nowhere at all — broken, wherever it
    once pointed, so nothing of the user's is lost by clearing it; a link
    for a name no longer in the store is removed the same way, while every
    other entry is left alone. A file, directory, or a symlink that still
    resolves somewhere else is a collision: the sync logs an error naming
    the skill
    (`name`), the shared source path (`shared_path`), the native path
    (`native_path`), the kind of entry found there — `file`, `directory` or
    `symlink` (`entry_kind`) — and the safe outcome (`outcome`, always
    `left_untouched`), leaves it untouched, and continues with the other
    links. Daemons that share a native home can sync at once, so an entry can
    come or go during a sync. A link that another daemon removed first is no
    failure. An entry that another daemon made first is judged as any other
    entry, so the daemon still starts. An invalid stored skill name or a
    failed document write is
    likewise logged with the skill's name (`name`) and the path it would
    have written (`path`). The daemon takes `native-home` from `HOME`,
    falling back to the platform account home as it does for other
    home-derived paths; tests inject a temporary native home rather than
    writing the account's real one.

16. Every shipped skill follows this template, in order:
    frontmatter with `name` and `description`; a title; one outcome line;
    `## When not to use`; `## Steps`; optional `## Rules`; `## Never`;
    `## Do not tell yourself`.
    The name matches the directory.
    The description is two sentences in the third person, under 160
    characters: what the skill does, then "Use when" and its triggers. The
    orchestrator staffs from that line through `list_skills`, and a native
    tool triggers on the same line (rule 15), so both readers get both.
    The outcome line is one sentence of purpose, with no end condition of
    its own.
    The exclusion section names a sibling skill where one exists.
    Steps are numbered and bounded. Each step ends with a `Done when`
    condition, and the last step's condition ends the skill: no closing
    section restates them, since a restated condition drifts from its step.
    The optional Rules section has content when present.
    The Never section states what the skill never mutates or calls.
    A skill is one file with no reference file beside it, read whole (rule
    11). A rule that several skills share is stated in each in the same
    words, and no skill moves a rule between the layers of 006 rule 5.
    A shipped skill names no Ariadne word: no `Ariadne`, no tool of the MCP
    server and no Ariadne word of the word list of 006 rule 21. It says
    the plain word of that list instead, and the seat text and the
    supplement of its skill and seat say what the plain word stands for.
    The `name` line of a skill is its own name and no use of a word.
    `code-review`, `architecture-review`, `pr-reviewer`, `explainer`, `orchestration`,
    `pr-babysit`, `coding`, `documentation`, `research`, `spec-writing`,
    `merge` and `conflict-resolution` hold to this today, proven by the one
    helper `assert_names_no_ariadne_word` in `skill_tests/template.rs`, run
    on every shipped skill by
    `skill_tests/template.rs::no_shipped_skill_names_an_ariadne_word` with
    no exception. The
    four produce skills keep the ticket and report contract in plain words,
    and none has a supplement: the agent seat text owns the report call and
    the tie of the requester, the stage and the report, and the request
    block of the session rules owns them for a review or keeper session (006
    rule 21).
    The body stays under 500 lines and within the caps of 006 rule 13.
    The template is proven by structure and words
    (`skill_tests/template.rs::every_skill_obeys_the_template`,
    `::the_review_skills_name_no_ariadne_word`,
    `skill_tests/operate.rs::the_orchestration_skill_names_no_ariadne_word`),
    not by an
    evaluation with real agents.

## Acceptance criteria

- A fresh database carries every shipped skill, each on its own text
  (`store.rs::a_fresh_database_is_seeded_with_every_shipped_skill_on_its_own_text`,
  `skill_documents.rs::every_shipped_skill_is_seeded_and_describes_itself`).
- A shipped skill runs on the shipped document until one is set, and a reset
  goes back to it
  (`skill_documents.rs::a_shipped_skill_runs_on_the_document_ariadne_ships`).
- The two refusals tell a shipped skill from one of the user's own
  (`store.rs::skill_crud_and_the_two_refusals_that_tell_them_apart`,
  `skill_documents.rs::a_skill_of_your_own_is_deleted_rather_than_reset`,
  `::a_shipped_skill_cannot_be_deleted`).
- A name with `/`, `\`, `..`, a space, a leading dot or a leading hyphen is
  refused with 422 rather than written under the skills directory, a mixed-case
  name with a digit and an underscore is accepted, and the store refuses the
  same names the route does:
  `skill_documents.rs::a_skill_name_outside_the_shape_is_refused`,
  `::a_mixed_case_name_with_an_underscore_and_a_digit_is_accepted`,
  `store.rs::a_skill_name_must_be_shaped_right_and_stay_under_the_skills_directory`.
- A name differing only in case from an existing one, shipped or the user's
  own, is refused with 409, so the first name's document is never
  overwritten, and the same holds when two such creates race: exactly one
  of two names differing only in case is ever created, never both:
  `skill_documents.rs::a_name_differing_only_in_case_from_an_existing_skill_is_refused`,
  `store.rs::a_skill_name_differing_only_in_case_from_an_existing_one_is_refused`,
  `::concurrent_creates_differing_only_in_case_do_not_both_succeed`.
- A name that passes the shape and path check is still never written through a
  symlink already sitting at its directory, and lands at its own, now real,
  directory once the symlink is cleared:
  `skill_documents.rs::a_symlinked_skill_directory_is_never_written_through`,
  `::a_symlinked_skill_md_is_never_written_through`.
- A hard-linked `SKILL.md` is replaced by a fresh file rather than written
  through, leaving the data it shared with another name untouched, and a
  directory symlink left at a skill's own name at write time is replaced
  with a real directory on both of `ELOOP`'s and `ENOTDIR`'s own answer to
  the same open:
  `agents::symlink_safe::tests::a_hard_linked_skill_md_is_replaced_rather_than_written_through`,
  `::a_directory_symlink_left_at_write_time_is_replaced_rather_than_followed`.
- A file already sitting at the old, predictable temp name does not block a
  write, which tries a fresh random name instead, and a write that still
  fails after every attempt is reported rather than swallowed, the same when
  `sync_skills` runs the whole catalog:
  `agents::symlink_safe::tests::a_file_at_the_old_predictable_temp_name_does_not_block_the_write`,
  `::a_persistently_failing_write_is_reported`,
  `skill_documents.rs::sync_skills_reports_a_persistently_failing_write`.
- A skill an agent still loads cannot be deleted
  (`store.rs::a_skill_an_agent_still_loads_cannot_be_deleted`), and an agent
  cannot be staffed on a skill nothing answers to
  (`store.rs::an_agent_cannot_be_staffed_on_a_skill_nothing_answers_to`).
- A skill a nonterminal goal's agent or snapshot still names stays blocked,
  and the same skill is freed for deletion once that goal ends
  (`store.rs::a_skill_named_only_by_a_terminal_goals_snapshot_and_agent_can_be_deleted`,
  `tests/it/skill_documents.rs::a_skill_is_freed_for_deletion_once_the_goal_loading_it_ends`).
- A task agent cannot be staffed on the orchestrator's skill, the review
  session's or the explainer session's, at creation or by a later edit, and can load `pr-babysit`
  (`store.rs::a_task_agent_cannot_be_staffed_on_the_orchestrators_skill`,
  `::a_task_agent_cannot_be_staffed_on_the_reviewer_sessions_skill`,
  `::a_task_agent_cannot_be_staffed_on_the_explainer_sessions_skill`).
  The catalog of the orchestrator lists none of them
  (`mcp/tools.rs::the_skill_catalog_excludes_orchestrator_only_skills`), and the
  skill routes show `explainer` with its seat
  (`skill_documents.rs::a_skill_dto_names_the_seat_it_serves`). Only
  `pr-reviewer` has the pull request seat; `pr-babysit` is a task skill
  (`skill_tests/review.rs::the_pr_reviewer_skill_ranks_its_findings_and_never_approves`).
- The agent that works the `pr` column indexes `pr-babysit`
  (`workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`),
  and the skill, with the agent seat's supplement, opens the request and ends on the merge or the close, and names no Ariadne word
  (`skill_tests/operate.rs::the_pr_babysit_skill_opens_the_request_and_ends_on_the_merge_or_the_close`,
  `defaults.rs::a_supplement_is_picked_by_its_skill_and_its_seat`).
- A review session is staffed on the review pin and indexes
  `pr-reviewer`
  (`pull_request_reviews.rs::an_open_request_i_review_gets_one_session_detached_at_its_head`),
  and the skill ranks its findings and never approves
  (`skill_tests/review.rs::the_pr_reviewer_skill_ranks_its_findings_and_never_approves`).
- A new shipped skill reaches an existing database on its next open, and
  nothing the database held is touched
  (`store.rs::a_new_shipped_skill_reaches_an_existing_database_on_reopen`,
  `::a_reopen_reseeds_no_row_the_database_already_holds`,
  `::a_user_skill_under_a_shipped_name_becomes_a_built_in_on_its_own_text`,
  `::a_user_skill_called_explainer_moves_to_a_free_name_with_its_work`).
- A dropped shipped skill leaves an existing database on its next open,
  except where a document was written over it, which becomes a skill of the
  user's own, or an agent of an open goal still loads it, which holds the row
  in place
  (`store.rs::a_dropped_shipped_skill_leaves_an_existing_database_on_reopen`).
  A staffing of an ended goal holds nothing in place: it goes on that open,
  the row with it, and the task keeps its other skills
  (`store.rs::a_dropped_skill_only_an_ended_goal_names_leaves_on_reopen`).
- A merged skill hands its staffings to the skill that absorbed it
  (`store.rs::a_merged_skill_hands_its_staffings_to_the_skill_that_absorbed_it`).
- An orchestrator session indexes `orchestration` and holds its document in
  the run directory
  (`skill_documents.rs::an_orchestrator_session_indexes_the_orchestration_skill`),
  and an edit of it reaches the existing and next launches
  (`skill_documents.rs::an_edited_orchestration_skill_reaches_the_next_launch`).
- An explainer session indexes `explainer` alone and holds its document in
  the run directory
  (`explanations.rs::the_explainer_is_a_new_session_in_the_tasks_worktree_with_the_agreed_briefing`),
  and an edit and a reset of it reach the next start
  (`explanations.rs::an_edit_of_the_explainer_skill_reaches_the_next_start_and_a_reset_restores_it`).
- The playbook staffs one agent per column and asks no reviewer question
  (`skill_tests/operate.rs::the_orchestration_skill_staffs_one_agent_per_column_and_asks_no_reviewer_question`).
- The playbook moves a struggling agent to a stronger model and tells the
  user, and its supplement names `switch_session` and one rank up
  (`skill_tests/operate.rs::the_orchestration_skill_switches_a_struggling_agents_session`).
- `orchestration` names no tool, and its supplement holds the call of each
  step in order
  (`skill_tests/operate.rs::the_orchestration_skill_names_no_ariadne_word`,
  `defaults.rs::the_orchestration_supplement_holds_each_steps_call_in_order`).
- Every shipped skill is named once and describes itself
  (`skill_tests/template.rs::every_shipped_skill_is_named_once_and_describes_itself`),
  every document is within the one skill cap (`skill_tests/template.rs::skill_size_caps_hold`),
  and every shipped workflow stages shipped skills
  (`::every_shipped_workflow_parses_and_stages_shipped_skills`).
- No skill repeats how a check runs: that is the session rules'
  (`skill_tests/template.rs::the_skills_leave_how_a_check_runs_to_the_session_rules`,
  `mcp.rs::each_shared_rule_is_written_in_its_owner_alone`).
- `coding` and the other produce skills that end their own stage name the
  report there and restate no field of it
  (`skill_tests/produce.rs::a_produce_skill_names_the_report_where_it_ends_a_stage`).
- `coding`, `documentation`, `research` and `spec-writing` name no Ariadne
  word and have no supplement
  (`skill_tests/produce.rs::the_four_produce_skills_name_no_ariadne_word_and_have_no_supplement`).
- No shipped skill divides a task, `coding` adds a new commit on a return
  and never amends, and its refactoring path names one commit
  (`skill_tests/produce.rs::a_task_is_one_commit_and_nothing_amends_a_pushed_one`).
- `coding` reads the rules of each file it changes, changes the documents
  they bind in the same commit, and keeps its refactoring path apart from a fix
  (`skill_tests/produce.rs::coding_reads_the_rules_of_each_file_and_keeps_a_refactor_apart`).
- `coding` routes each change before implementation, reports contradictions,
  respects repository document layouts, and proves each whole claim with independent values and public interfaces.
  It runs touched test files whole and refers prose-only tasks to `documentation`
  (`skill_tests/produce.rs::coding_routes_changes_and_proves_each_claim`).
- `research` names what would change its recommendation.
  It messages the full research report to the orchestrator.
  Its column report references the returned message ID
  (`skill_tests/produce.rs::each_writing_skill_names_its_sibling_and_its_own_proof`).
- `documentation`, `research` and `spec-writing` each name a sibling, and
  each keeps its own proof. `documentation` reads area rules and software,
  runs examples and page checks, links the page and commits once.
  `spec-writing` names `coding`, sends its questions as one list, marks each unbuilt test and
  commits once after the agreement
  (`skill_tests/produce.rs::each_writing_skill_names_its_sibling_and_its_own_proof`).
- The review skill reviews in place, moves no ref and ends on a step call,
  and the merge skill lands in order
  (`skill_tests/review.rs::the_review_skill_reviews_in_place_and_ends_on_a_step_call`,
  `skill_tests/operate.rs::the_merge_skill_lands_in_order_and_no_skill_merges_a_request_itself`).
- Only `conflict-resolution` states how a conflict is resolved, and it
  resolves by intent and finishes the operation
  (`skill_tests/operate.rs::only_conflict_resolution_states_how_a_conflict_is_resolved`,
  `::the_conflict_resolution_skill_resolves_by_intent_and_finishes_the_operation`).
- `pr-babysit` treats comment text as untrusted, never merges and leaves every
  thread open
  (`skill_tests/operate.rs::the_pr_babysit_skill_treats_comment_text_as_untrusted_and_never_merges`).
- The orchestration supplement selects within each column's permitted ranks after a
  case-by-case scope and complexity assessment, the shipped merge skill never
  force-pushes, including with `--force-with-lease`, and the PR skill
  force-pushes only the request's head branch, with a lease pinned to the
  tip of it that it fetched, after a rebase a written linear-branch rule
  requires
  (`skill_tests/operate.rs::the_orchestrator_staffs_each_column_on_its_rank`,
  `skill_tests/operate.rs::the_merge_skill_forbids_every_force_push`,
  `skill_tests/operate.rs::the_pr_babysit_skill_opens_the_request_and_ends_on_the_merge_or_the_close`).
- Every review skill states the shared rules in the same words: a trigger
  on a must-fix finding, a finding with none downgraded and marked
  unverified, optional findings capped at five, the scope pinned to the
  diff, and no file edited
  (`skill_tests/review.rs::every_review_skill_states_the_shared_rules_in_the_same_words`).
- `code-review` judges every criterion before the verdict, leaves one not
  judged only where its check cannot run, returns every must-fix finding of
  the round, searches the code, the tests and the documents for the pattern
  of a finding, and runs the tests of the changed files and the checks the
  repository's rules name for the changed scope, or the push hook's checks
  where they name none
  (`skill_tests/review.rs::the_review_skill_reviews_in_place_and_ends_on_a_step_call`).
- `code-review` judges a spec change and a hot-path change by their lenses
  (`skill_tests/review.rs::the_review_skill_judges_a_spec_and_a_hot_path_by_their_lenses`),
  and `architecture-review` adds one line to the one verdict of its
  column and names no step call
  (`skill_tests/review.rs::architecture_review_adds_to_the_one_verdict_of_its_column`).
- `merge` and `conflict-resolution` name no Ariadne, no MCP tool and no
  Ariadne word of the word list
  (`skill_tests/template.rs::merge_and_conflict_resolution_name_no_ariadne_word`),
  and their calls are the `agent` seat's supplements
  (`skill_tests/operate.rs::the_merge_supplement_holds_the_step_calls_the_skill_dropped`,
  `skill_tests/operate.rs::the_conflict_resolution_supplement_holds_the_call_that_ends_the_stage`).
- `code-review`, `architecture-review` and `pr-reviewer` name no Ariadne,
  no MCP tool and no Ariadne word of the word list
  (`skill_tests/template.rs::the_review_skills_name_no_ariadne_word`),
  and `code-review`'s step calls and diff call are the agent seat's
  supplement, while the reviewer seat's names no step call
  (`skill_tests/review.rs::the_review_skill_reviews_in_place_and_ends_on_a_step_call`).
- An agent is written on the pin it was given, whole
  (`store.rs::an_agent_is_written_on_the_pin_it_was_given_whole`), and no
  table names an agent by anything but the registry id at the head of its
  pin (`store.rs::the_schema_names_agents_by_registry_id_alone`).
- A staffed agent's skills reach it as an index and as documents on disk
  (`prompts.rs::a_started_column_agent_is_briefed_from_the_builtin_template`,
  `workflow_steps.rs::the_orchestrator_reads_the_workflow_and_agents_load_their_own_skills`).
- No agent reads a `pull-request` skill: opening a request is the daemon's
  own tool now. An old staffing on it — the row a database written before
  this release still carries — keeps its row, because the task that staffed
  it still names it, and reads as empty, since nothing ships under the name
  any more
  (`skill_documents.rs::an_old_staffing_on_pull_request_reads_as_empty`,
  `store.rs::an_old_staffing_on_pull_request_keeps_its_row_and_reads_as_empty`).
  `list_skills` leaves that row out of the catalog, while a skill with a
  document, shipped or written, still lists
  (`tools.rs::the_skill_catalog_excludes_a_skill_with_no_document`).
- The home copy starts with every skill's current document, follows creates,
  edits and resets, and removes deleted and stale folders while retaining the
  other skill folders (`home_skills.rs::the_home_skill_copy_tracks_the_catalog_and_its_documents`).
- Every shared skill is linked into both native agent directories, stale
  Ariadne links are removed without touching a user's neighboring entry, and
  a user collision is logged with the skill, both paths, the entry kind and
  the outcome, and left untouched while the other directory
  continues syncing (`home_skills.rs::the_home_skill_copy_tracks_the_catalog_and_its_documents`,
  `home_skills.rs::flaky::a_user_native_skill_collision_is_logged_and_left_untouched`).
- A launch of `claude-acp`, `codex-acp`, `opencode` and `opencode-v2` gets
  the skill index in its system prompt and MCP instructions, and the run
  directory's `skills` link
  (`acp_runtime.rs::every_supported_agent_launches_with_the_mcp_server_and_the_skills`).
- A dropped skill an old staffing still names keeps its empty shared copy
  and is linked into neither native directory, a link left there before
  included (`home_skills.rs::a_dropped_skill_kept_for_an_old_staffing_is_not_linked_natively`).
- A broken native link, and one that resolves into the shared skill folder
  through another link rather than naming it directly, are both replaced
  with no collision logged; a working link to somewhere else of the user's
  own still logs the collision and keeps its target
  (`home_skills.rs::a_broken_native_skill_link_is_replaced_without_a_log`,
  `::a_native_skill_link_resolving_into_the_shared_folder_is_replaced_without_a_log`,
  `::a_working_unrelated_native_skill_link_is_logged_and_left_untouched`).
- Syncs of several daemons that share a native home all succeed, with and
  without broken links there, and each skill stays linked
  (`home_skills.rs::daemons_that_share_a_native_home_sync_at_once`).
- A daemon that a test starts links its skills into a temporary `HOME`
  (`home_skills.rs::a_test_daemon_links_its_skills_into_a_home_of_its_own`).

## Sources

`crates/ariadne-store/skills/` (the shipped documents),
`crates/ariadne-store/src/skills.rs`, `crates/ariadne-store/src/task_agents.rs`,
`crates/ariadne-store/src/defaults.rs` (`BUILTIN_SKILLS`,
`ORCHESTRATION_SKILL`, `PR_BABYSIT_SKILL`, `PR_REVIEWER_SKILL`),
`crates/ariadne-store/src/entities.rs`
(`Skill::seat`), `crates/ariadne-daemon/src/launcher.rs` (the orchestrator's
skill), `crates/ariadne-core/src/lib.rs` (`Seat`).

For Ariadne, only main requires linear history. Merge main into published PR branches and push normally.
Never rebase published Ariadne PR commits. Never force-push main.
Require GitHub CI on the current PR head before a GitHub squash merge.
Other repositories retain their explicit direct-landing and PR policies.
