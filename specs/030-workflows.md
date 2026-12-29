---
id: workflows
status: current
updated: 2026-12-29
areas: [core, store, api, daemon, prompts, cli]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-daemon/tests/it/standalone_tasks.rs
  - crates/ariadne-daemon/tests/it/remote_tasks.rs
  - crates/ariadne-core/src/workflow.rs
  - crates/ariadne-core/src/state_machine.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/template.rs
  - crates/ariadne-store/src/skill_tests/operate.rs
  - crates/ariadne-daemon/tests/it/pull_request_reviews.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-daemon/tests/it/workflows.rs
  - crates/ariadne-daemon/tests/it/explanations.rs
  - crates/ariadne-daemon/tests/it/workflow_steps.rs
  - crates/ariadne-daemon/tests/it/resume.rs
  - crates/ariadne-store/src/tasks.rs
  - crates/ariadne-daemon/tests/it/workflow_pull_request.rs
  - crates/ariadne-daemon/tests/it/stacked_dependencies.rs
  - crates/ariadne-daemon/tests/it/prompts.rs
  - crates/ariadne-daemon/tests/it/plan_finalize.rs
  - crates/ariadne-daemon/tests/it/repositories.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-cli/src/commands/doctor/checks.rs
---

# Workflows

A workflow is a linear kanban of columns. Every goal runs on one: the goal
snapshots the columns, every task is staffed one agent per column that has
no `session:` key, and a task
walks the columns on one branch in one worktree until the last column's gate
lets it finish. This spec is the whole account of that engine: the document
that defines a workflow, the catalog Ariadne ships, the routes over it, the
staffing, the step moves, the gates, the prompts, the pull request column, and
the schema that replaced the fixed author/reviewer/landing pipeline.

## Scope

In: the workflow document's syntax, the catalog rules it follows (017 rules 5
to 9), the `merge` skill, the daemon routes over the catalog, goal snapshots,
column staffing, step moves and their gates, the shared worktree, prompt
delivery, retries, the `pr` column, and the schema that replaced the fixed
pipeline.

Out: the transition table the step moves sit inside (001), the orchestrator
that writes and staffs the tasks (003), the channel the agents talk on
(018), what the forge holds of a request (026), the CLI (014) and the
desktop (015).

## Behavior

## The document syntax

```
workflow develop-review-merge
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier, flagship
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    skills: code-review
    ranks: balanced, frontier, flagship
  merge[Merge]
    Land the task on the base branch.
    skills: merge
    session: develop
    gate: merged
```

1. The first non-blank line is `workflow <name>`. The name is kebab-case.
2. A column line is `<id>[<Title>]`. The id is kebab-case. Ids are unique in
   one document.
3. Every non-blank line after a column line and before the next column line
   belongs to that column.
4. A body line `skills: a, b` names the skills, comma-separated. `ranks:
   a, b` names the column's capability band: one or more of `fast`,
   `balanced`, `frontier`, `flagship`, `local`, comma-separated, unordered, each at most
   once — a column that lists more than one lets planning staff it on any
   rank it named. `ranks:` with no word, or a word that repeats another in
   the same list or that names none of the four, is refused naming the
   line. `session: <column id>` names the earlier column whose session this
   column runs in (Running a goal, rule 15). The id must name a column above this one, and that
   column has no `session:` key of its own. A column with `session:` has no
   `ranks:`, in either order. A breach is refused naming the line of the
   second key. `gate: <word>` names one of `committed`, `pushed`, `merged`,
   `request-merged`. Each key appears at most once per column. Every other
   body line is a description line. The description joins its lines with
   one space. Skills, ranks, session, gate and description are all optional; `rank:`
   (singular) is not read as a compatibility alias for `ranks:` and falls
   through to a description line instead. A column's description names
   what its agent does, in one line; what its skill says is the skill
   document's to say, not the description's to repeat.
5. Blank lines are ignored. Indentation is ignored. At least one column is
   required.
6. A document that breaks a rule is refused with the line number and one
   sentence.

`ariadne_core::workflow::parse` reads this syntax into a `Workflow { name,
steps: Vec<WorkflowStep> }`, each step carrying its `id`, `title`,
`description`, `skills`, its capability band `ranks`
(`Vec<ariadne_core::models::ModelRank>`, empty where the document named
none), an optional `session` (the id of the earlier column it runs in) and
an optional `gate` (`ariadne_core::workflow::StepGate`). The
document spells a gate's fourth word with a hyphen, `request-merged`, like
every other kebab-case word in it; the wire spells the same gate
`request_merged`, like every other wire enum (011).

## The catalog

1. A workflow is stored the way a skill is (017 rules 5 to 8): a `NULL`
   document while it runs on the text Ariadne ships, seeded by name on every
   open, a built-in reset rather than deleted, and a workflow of the user's
   own deleted rather than reset. The same open adopts a user workflow under
   a name the catalog gains, and prunes a built-in the catalog drops that
   holds nothing of anybody's.
2. Ariadne ships `develop-review-merge` with `develop` (`fast`, `balanced`,
   `frontier`, `flagship`; `committed`), `review` (`balanced`, `frontier`, `flagship`; no gate), and
   `merge` (`session: develop`, no ranks; `merged`) columns, and `develop-review-pr`
   with the same `develop` and `review` bands and gates, then `pr[Pull request]`
   (`session: develop`, no ranks; `request-merged`). `merge` stages `merge`, `pr` stages
   `pr-babysit`. The last column of each runs in the develop session (rule 15),
   so a task of either has two agents and two sessions, `develop` and
   `review`: the develop session lands the task in `merge`, and keeps the
   request in `pr` until it merges or closes; a return from `review` to
   `develop` continues it. The develop agent holds `coding` then `merge`
   (or `pr-babysit`). `develop-review-merge` is the default of every repository
   that names none (`DEFAULT_WORKFLOW`). Ariadne ships no other workflow: a
   pull request operation runs on no workflow of the catalog (rule 11
   below). The orchestrator assesses each task
   case by case, chooses the smallest capable eligible model, and chooses a
   more powerful eligible model only where the task demands justify it.
3. A save — a create or a document write — parses the document and refuses a
   document that breaks a syntax rule, naming the line. It also refuses a
   document whose `workflow <name>` line does not equal the row's name, and
   a document whose `skills` name a skill no row answers to, or the
   orchestrator's skill (`orchestration`) or the one a reviewer pull request
   session loads (`pr-reviewer`) — neither staffs a task agent, which is
   what a workflow column does. `pr-babysit` is allowed: the `pr` column of
   `develop-review-pr` stages it. A create under `pr-review` or
   `pr-babysit` is refused as a reserved name (rule 11).
4. The `merge` skill is shipped alongside the two workflows
   (`crates/ariadne-store/skills/merge/SKILL.md`). Its agent lands the
   reviewed task or returns it, and fixes no code: it never changes a file
   of the task, except to resolve a conflict in its step 2, and commits nothing but the merge of its step 2 and the
   squash. The steps: fetch the
   base where a remote exists; read the repository's history rules and test
   whether the branch is published with `git ls-remote --heads`, then merge
   the upstream into a published branch and rebase an unpublished one onto
   it (a rebase or merge that stops on a conflict goes to
   `conflict-resolution`, which alone states the conflict method, and whose
   document the skill locates as `../conflict-resolution/SKILL.md` beside
   its own, since the briefing's index names a path only for a staffed
   skill); note the head revision, then squash onto the merge base with a
   message of a subject in the repository's commit convention, a body of up
   to three sentences and no other line, and where the squash commit fails
   restore the noted revision with `git reset --soft`, apply the failure
   routing below for a hook failure, and return any other commit failure with
   the cause, never running `git reset --hard`; check `git diff --stat`; push `HEAD:<base>` where a remote
   exists, one push at a time — a shell that returns before the hook ends
   is a push still running, waited for and never started again — then
   fast-forward the base branch in the primary checkout — the `Repo:` path
   of the briefing, which the skill calls the primary checkout of the
   repository — and pass the work with the report and the full sha of the
   base branch, read with `git rev-parse`, as the merge commit. The skill
   names no Ariadne word; the `agent` seat's `merge` supplement owns the
   call: `complete_step` with that sha as `merge_commit`, and `fail_step`
   with the check's output for a failed check on a file of the task
   (`skill_tests/operate.rs::the_merge_supplement_holds_the_step_calls_the_skill_dropped`). The repository's hooks run the suite at that push, and
   the agent runs no check the push hook runs, except the checks
   `conflict-resolution` runs on a conflict in step 2; with no remote, the agent
   runs the checks the repository names for a landing. The squash goes
   onto the merge base rather than the base branch's or the upstream's
   name, since the base can move while the push runs. A failure has one
   owner, and the skill's rules are read in order, the first that fits
   applying: a failed check — a hook that fails is one, never a moved base
   — that names a file of the task goes back to the previous column
   through `fail_step` with the check's output; a failed check that names
   no file of the task goes to the requester, the orchestrator, through `post_to_session`,
   and nothing lands; else the base moved — a push rejected as not a
   fast-forward, a `git diff --stat` that lists a file the task did not
   touch, or a fast-forward that fails — and the agent starts again from
   the fetch. It never
   force-pushes any branch or remote, including with `--force-with-lease`.
   No skill merges a request. A human merges it, or GitHub does when auto-merge is on (026 rule 17a).
   It obeys the STE rules and
   size caps of 006 and the shipped-skill tests of `skill_tests/`, the
   same as every other skill in the catalog.
5. The daemon exposes the catalog at `/v1/workflows`, mirroring the skill
   routes (017) and their error codes:
   - `GET /v1/workflows` — list every workflow, shipped and written.
   - `POST /v1/workflows` — create one of the user's own; 201, or 409 on a
     taken name or an invalid document.
   - `GET /v1/workflows/{name}` — 404 `workflow_not_found`.
   - `PUT /v1/workflows/{name}` — write a new document over one's; 404 or
     409.
   - `POST /v1/workflows/{name}/reset` — put a built-in back on its shipped
     text; 409 on a workflow of the user's own.
   - `DELETE /v1/workflows/{name}` — 204, or 409 on a built-in, or 409
     `workflow_in_use` on a workflow a repository names, or one a goal names
     while that goal is not yet `completed` or `cancelled`. A workflow named
     only by a terminal goal is free to delete: nothing more will ever staff
     a task off that goal's own snapshot, so the name it kept no longer
     matters.
   - `POST /v1/workflows/parse` — parse a document without saving it
     anywhere; 200 with its name and steps, or 400 `workflow_invalid` with
     `details.line` and the message.

   `WorkflowDto.document` is the effective text: the override, or the
   shipped one. Every write publishes a fat domain event —
   `workflow_created`, `workflow_updated`, `workflow_deleted` — on
   `/v1/events/stream`, carrying the whole `WorkflowDto` the way a skill
   event does. The desktop's workflow editor and its New workflow dialog
   alike write a draft against this same `parse` route for their live
   preview and their editor's error marks; the UI rules for both are in
   015, not here.

## Running a goal

1. A goal takes its named workflow, else its first repository's default
   (`repositories.default_workflow`, `develop-review-merge` where none was
   set). `goals.workflow` is never null. The first repository follows the
   existing path and base branch ordering. Creation copies each column into
   `goal_steps` in order — id, title, description, skills, ranks, gate,
   every listed rank snapshotted whole — so later catalog edits affect
   later goals only. `GoalDto.workflow` and `GoalDto.steps` carry the
   snapshot; `RepositoryDto.default_workflow` the default. A repository's
   default changes no existing goal.
2. A task is staffed one `agent` per column, each with its own model, effort,
   skills and brief (`AgentAssignment { step, skills, model, effort, brief
   }`; `CreateTaskRequest.agents`, `UpdateTaskRequest.agents`). A column
   with a `session:` key takes no agent (rule 15). An agent
   naming a column the goal's workflow has none of, a column staffed
   twice, or a column with `session:`, is refused by name. Empty skills
   inherit the column's. A step agent
   can load `pr-babysit`; `orchestration` and `pr-reviewer` are refused
   (017 rule 10). While the goal is in `planning` a task may leave columns
   unstaffed, so the orchestrator can staff in several calls; `finalize_plan`
   refuses a plan with a task that has a column nobody staffs, naming the
   task and the column (003 rule 10). Once the goal is active a task is
   runnable the moment it is written, so a create or an edit that leaves a
   column unstaffed is refused by name, and a retry of such a task is
   refused the same way (rule 7). A task the scheduler finds runnable with a
   column unstaffed all the same — one written while the goal was still
   planned, left that way when the goal went active — fails before it
   starts, naming the column, and spends no launch. `update_task.agents` replaces the complete staffing while the
   task is `pending`, `ready` or `failed`: an agent already on its column
   keeps its row, and with it the sessions and usage that name it;
   a column staffed for the first time gets a new row; two rows on one
   column fold into the first; a column the edit leaves out loses its agent
   only while nothing names it, and is refused by name otherwise. A session
   on a staffed agent reports that agent's column as its own `step`
   (`SessionDto.step`); an orchestrator or PR session,
   carrying no staffed agent, reports none. `GET /v1/sessions`'s listing DTO
   carries no `step` of its own, so its JSON stays what it was; a reader of
   the listing finds a row's column on the task behind it instead (014
   rule 26).
3. All columns share the task's branch and worktree (002). The task starts
   in the first column and stays `in_progress` between columns: the column
   it is on is `TaskDto.step`. Only the current column's agent receives work
   or watchdog attention (009 rule 5). The agent of a column with
   `session:` is the agent of the column it names (rule 15). Other column
   agents remain idle until their column becomes current.
4. `POST /v1/tasks/{id}/step/complete` takes `reason` and optional
   `merge_commit`. It moves forward one column, or finishes the task from
   the last column. `POST /v1/tasks/{id}/step/fail` takes `reason`. It moves
   back one column, or fails the task from the first column. Every call
   needs a nonempty reason. Only the current column's agent can call either
   route; another column's agent, the orchestrator and the user receive 403.
   The shared session of rule 15 calls them in each of its columns, and
   receives 403 in each other column.
   Every move writes its source column, target column and reason into one
   transition (`TransitionDto.from_step`, `to_step`). A move that reaches a
   status — `finished`, `failed` — is a transition of the table (001 rule
   5), by actor `agent`. `complete_step`'s `reason` is the column report,
   and `fail_step`'s is the return report, each owned by that tool's
   description (013 rule 4).
5. Completion checks the column's gate before moving:
   - `committed`: at least one commit past the base, with a clean worktree;
   - `pushed`: the remote holds the branch tip;
   - `merged`: the supplied merge commit and the task branch are ancestors
     of the base branch. Where a remote is configured, the daemon fetches
     its base first and checks that fetched tip. If that fetch fails, the
     daemon logs a warning and checks the current remote-base ref instead;
   - `request_merged`: a fresh forge read says the task's request merged.
   A completion with `no_change` (`CompleteStepRequest.no_change`) says the
   task has nothing to land, because its work is on the base already. Each
   gate then passes only where the task branch holds no commit past its
   base and the worktree is clean, and refuses the completion otherwise. A
   refused `committed` gate names `no_change` as the way out for such a
   task. The review column judges the claim, the merge column skips the
   landing, and the request column opens no request (`coding`,
   `code-review`, `merge`, `pr-babysit`).
   A column with no gate moves on the reason alone. A gate that fails
   returns 409 `step_gate_failed` and leaves the task in place. A stored
   gate word no `StepGate` answers to refuses the completion without moving
   the task. The current agent can open the task's request before completing
   its column.
6. First entry to a column uses `StepBriefing`, carrying the task, the
   column's title, description and skills (`Skills:`, the column's own,
   or `none`), the base branch and the summary
   the previous column completed with. A later entry uses `StepReturn`, with
   `forward`, `back` or `retry` and the reason of the move. `AgentResume`
   nudges the current column alone. Each entry's transition owns its
   delivery mark (`step_briefed_at`): the runtime claims that mark right
   before it writes the prompt and releases an unwritten claim, so a queued
   prompt counts only once written and repeated scheduler passes queue it
   once (009 rule 6, 018 rule 8). A stale entry is skipped if another column
   already owns the task. A pass hands an entry only to the column the entry
   moved the task to: a pass that read the task before its column completed
   finds the next column's entry newest, neither starts nor briefs an agent
   for it, and leaves it to the pass the move wakes, which reads the task
   afresh.
7. The agent seat text's stop rule (006 rule 5) binds every column alike.
   No skill names its own limit on an attempt.

   Any step agent can fail the task with `fail_task` (001 rule 6). A retry
   puts the task back on the first column and reuses its agent's
   conversation where one exists on the pin the agent still has; an agent
   whose model or effort an edit moved gets a fresh session on the new pin,
   and the old session stays as history (011 rule 11). The daemon refuses a
   retry of a task with an unstaffed column, naming the column, until
   `update_task` staffs it.
   Finished, failed and cancelled tasks stop every task agent. A finished
   task uses the configured worktree cleanup; a failed or cancelled task
   keeps its worktree, so the work is recoverable.
   A finished or failed task's agent keeps its running turn, so the step
   call that ended the task returns its result to the agent. The daemon
   kills the agent when that turn stops, or when `Timeouts::turn_end_grace`
   runs out, whichever comes first. An agent with no running turn is killed
   at once. A user's cancel of a task or a goal kills its agents at once. A
   finished task's worktree and branch go after its agent processes exit.
8. The orchestrator briefing names the workflow and one line per column — its
   id, title, skills, capability band and gate — where it named the landing
   before (003 rule 1, `ORCHESTRATOR_BRIEFING`'s `{workflow}` and
   `{columns}`). A column with a `session:` key ends its line with
   `Session: <column id>. Staff no agent on it.` The `create_task` and
   `update_task` texts tell the orchestrator the same (013).
   Step sessions carry seat `agent`, share the task branch, and load their
   assigned skill documents. `TaskUsageDto { total, agents }` names each
   agent's column; `GoalUsageDto { total, orchestrator, agents }` splits the
   goal's.
9. The schema holds no pipeline for this spec to replace: `goals.workflow`
   is `NOT NULL REFERENCES workflows (name)`, and
   `repositories.default_workflow` is `NOT NULL DEFAULT
   'develop-review-merge'`. `task_agents` keys an agent by `step`, not by a
   seat; `agent_sessions.seat` is `orchestrator`, `agent` or `reviewer`;
   there is no `messages` table (0025); `task_transitions.actor` is
   `orchestrator`, `agent`, `daemon` or `user`. There is no `task_picks`
   table, no `tasks.picked_agent_id` and no `goal_repositories.goal_branch`.
   A database on a schema this release does not ship — the fixed
   author/reviewer/landing pipeline this spec replaced included — is
   refused at open with the pre-squash message, naming the file to delete:
   Shipped migrations never change, so such a database is recreated rather than edited
   (016 rule 9). `goal_steps.ranks` is a non-null JSON array.
10. The `pr` column of `develop-review-pr` stages `pr-babysit`. Its agent
    pushes the branch and opens the request through `open_pull_request`
    once, as the agent seat's `pr-babysit` supplement says; a repeat returns the
    same URL, and a session that starts with the request already open skips
    straight to reading its news. The
    request's news goes to that agent (026): its session is the request
    DTO's `session_id`, its tools accept that session, and an idle agent
    waits on the forge without a quiet nudge (009 rule 41) — the session
    rules of its seat say never to check the request on its own instead
    (006 rule 5). The daemon decides readiness from forge evidence alone (031). The agent
    reads the request and unanswered comments, and verifies each ask at the head.
    It puts all accepted asks, suggestions and failures caused by its change in one batch per wake.
    It keeps related changes in one commit and unrelated changes in separate commits within that batch.
    It runs the checks of changed files, pushes once, then replies once per comment.
    A fix reply reads `Fixed in <short sha>:` then one sentence on what changed.
    A kept-code reply reads `Not changed:` then one sentence on why the code stays.
    A question gets one sentence; a thanks gets nothing.
    A new ask gets action.
    The first rejection of its outcome gets one answer with evidence.
    This can be a fix or one sentence on what the head does.
    This includes `Still there:` and a human's pushback.
    The second rejection goes to the user with a one-line reason, no reply and no further fix. The supplement of each seat names `escalate_comment` for it.
    It answers a comment of
    the other side on the conversation once (026 rule 16), and posts no
    status comment. It reports no readiness and marks no draft. A finding carrying a suggestion
    block the agent accepts is applied rather than rewritten, except where
    it fails to compile or pass; one it does not accept keeps the code,
    with a reason. It works from the one list of failed checks the news
    carries at the final rollup (026 rule 12), reproduces each at the head,
    and fixes every failure the request's own change causes in one batch;
    any other
    failure — the base, a flaky test, the forge — is fixed by nobody
    here: the task's agent posts it to the orchestrator once through
    `post_to_session`, and a keeper asks the user once (032). Repository
    history rules choose its branch update, allowed inside a fix batch, for confirmed base conflicts or when news says the forge requires it, done
    before the batch's checks run: where they require a linear request
    branch in words it rebases; otherwise it merges. A rebase or merge
    that stops on a conflict goes to `conflict-resolution`, whose document
    the skill locates as `../conflict-resolution/SKILL.md` beside its own,
    as `merge` does (rule 4). Confirmed conflicts permit resolution commits without review or CI fixes.
    They are handled before unrelated pending checks, using the same branch update and push.
    A fix batch runs the tests, the lint and the
    format check of the files it changed; a base update with no fix runs
    no check, since the hook runs at the push and the forge's checks run
    on the head. After a
    merge, it pushes only when the update fast-forwards, `HEAD:<head>`,
    the request's head branch, on either seat; a keeper's briefing spells
    that command with its remote (032 rule 4). A rebase replaces
    the head branch's pushed commits, so after one it pushes that
    branch alone with `--force-with-lease` pinned to the tip of it that
    it fetched, the lease and the target both naming the head branch, since
    a keeper's local branch is not the head branch;
    it first takes in every commit others pushed there, and a lease that
    fails, like any rejected push, is reported and not pushed again. It never
    force-pushes another way or another branch, pushes to another
    branch, or amends a pushed
    commit outside that rebase. A rebase can replace commit ids,
    so a reviewer uses incremental scope only while its previous reviewed
    commit remains an ancestor; otherwise it reviews the full current
    diff and does not reuse check evidence that no longer covers it. It
    reads the head again after its fixes. The daemon marks a checked draft ready for review
    and raises readiness attention from current forge evidence (026 rule 27, 031 rule 15). On
    merge, it brings the remote base into the checkout — the primary
    checkout, the `Repo:` path of the briefing, as `merge` names it —
    before completing
    the step. An open request fails the `request_merged` gate with 409
    at `complete_step`; a fresh forge read that says merged lets the
    step finish, and a late call refused because the daemon already
    finished the task needs nothing more. A close is
    news and finishes nothing: the agent fails the task. The daemon
    advances a merged request column itself if its agent falls quiet for
    the quiet nudge, and finishes the task when that column is last; a
    later column runs when one follows. Cleanup stops every agent,
    removes the worktree and branch, and removes the request row and its
    marks.
    A `request-merged` column of a task with no request waits while a
    dependency of the task has not finished. The daemon starts no agent for
    it, and the task's wait reads `waits for every upstream request to
    merge`. The develop and review columns before it run as usual. Once every
    dependency finished, the daemon merges the base branch into the branch
    of a task that started on its upstream branches (001 rule 10), before
    the column's agent gets its briefing. The request then shows only the
    task's own change. A base merge that conflicts fails the task, names the
    files, and asks for the merge on the first column at the retry.

11. A pull request operation runs on no workflow of the catalog. Ariadne
    fixes the one column of each operation in code
    (`defaults::pr_operation_step`): for `review` the column is
    `review[Review]` and loads `pr-reviewer`; for `babysit` the column is
    `babysit[Babysit]` and loads `pr-babysit`. Both columns allow the
    `balanced`, `frontier` and `flagship` ranks and wait on the `request-merged` gate.
    The task of an operation, which belongs to no goal, snapshots that
    column and records `pr-review` or `pr-babysit` as its workflow name
    (`defaults::pr_operation_workflow`). Those two names are reserved: a
    workflow create under either is refused, and no goal or repository
    default can name either, since no catalog row has it. The task of the
    operation is 029's to start and to end, for a
    babysit as for a review (032 rule 7b). An upgrade drops both catalog
    rows, with any edit the user wrote over them
    (`migrations/0028_drop_pr_operation_workflows.sql`). An open operation
    keeps the columns it snapshotted. An older upgrade added the gate to custom
    operation workflows and to active goal snapshots, and preserved
    completed snapshots
    (`store.rs::operation_gate_upgrade_preserves_custom_settings_and_history`).

12. A remote worker task saves its source workflow name and all workflow columns per task.
    It saves staffing independently of a local goal. Local workflow catalog edits do not replace these columns.
    Incomplete drafts can receive staffing before authorization (001 rule 22).
    Authorized tasks use the saved column order and gates through the normal lifecycle.
    They use worker prompt templates and worker repository permissions at launch, as local tasks do.
    Every column shares the task worktree. Remote branches start at the fetched remote base (001 rule 16).

13. A goal-less task with a workflow uses its own named workflow and snapshots its columns at creation.
    It requires one agent for each column, with the same staffing checks as goal tasks.
    It walks the saved columns through `complete_step` and `fail_step`, with their saved gates.
    Catalog edits do not change its columns. Its worktree uses `worktrees/tasks/<task-tail>-eng`.
    `TaskDto.workflow` names its saved workflow. `TaskDto.steps` carries its saved columns.
    Goal tasks carry null and an empty array in these fields and keep their existing behavior.
    The reserved `pr-review` and `pr-babysit` workflows remain on their operation routes.
    Goal-less creation refuses them with the same reason as an ordinary goal.
14. A goal-less task on any ready host may have no workflow, with the behavior of 001 rule 26.
    `agents[].step` is optional in the request: a task with a workflow refuses an agent that names none.
    A task of a goal still requires a workflow and keeps rules 1 through 13.
15. A column with `session: <column>` runs in the session of the agent of
    the named column. The task takes no agent for it: the create and update
    routes refuse one and name the column, and the task's agent list has no
    entry for it. It does not count as unstaffed, so `finalize_plan`, a
    retry and the scheduler accept the task without it.
    The agent of the named column holds the skills of its own column, then
    the skills of each column that names it, with no repeat. Explicit
    skills in the staffing replace only the skills of its own column.
    When the task enters the column, the daemon sends the step briefing to
    the session of that agent and starts no other session. Where that agent
    has no live process, the daemon resumes or replaces its conversation by
    the rules of any column agent (011 rule 11, 009 rule 23). The step calls
    of that session succeed in each of its columns. Request news, posts and
    resume messages for the column go to that session. A model switch of
    the session moves the pin of that agent, so it applies in each of its
    columns, and the successor is briefed on the current column. The gates
    of the column, `merged` and `request-merged` included, work as in rule
    5. A session's `step` stays the column of its agent while the task is
    in a column that names it. A workflow with no `session:` key runs as
    before.
16. An explainer (044) runs beside the columns of a task and works none of
    them. It runs on the model of the agent of the first column. The gates
    and the step calls do not see it. Cleanup ends the agents of the columns,
    and ends an explainer only when it removes the worktree.

## Acceptance criteria

- Rule 16: `explanations::the_explainer_runs_on_the_pin_of_the_first_column`,
  `explanations::the_explainer_acts_on_no_task_and_reads_no_other_change`,
  `explanations::a_cleanup_ends_the_explainer_only_with_its_worktree`.
- Rule 13: `far_tasks::source_references::a_goal_less_far_task_has_no_source_goal_and_accepts_cancel_and_retry`.
  Worker columns and gates: `remote_tasks::goal_less_remote_columns_keep_their_gates_and_can_retry`.
  No workflow: `remote_tasks::a_remote_task_without_a_workflow_finishes_or_fails_at_its_agent_call`.

- Rule 14: `standalone_tasks::a_task_with_no_workflow_is_finished_by_its_agents_complete_step`, `standalone_tasks::a_failed_task_with_no_workflow_runs_again_after_a_retry`, `standalone_tasks::a_no_workflow_task_refuses_any_staffing_but_one_agent_with_no_step`.

- Rule 13: `far_tasks::source_references::far_goal_less_admission_uses_the_local_workflow_reasons` proves shared admission reasons.

- Rule 13: `standalone_tasks::admission_refuses_missing_context_dependencies_and_reserved_workflows`, `standalone_tasks::saved_columns_run_without_a_goal_and_cleanup_after_finish`, `standalone_tasks::retry_cancel_and_saved_columns_survive_a_restart`, `standalone_tasks::openapi_describes_goal_less_creation_and_task_columns`.

- Rule 12: `remote_tasks.rs::saved_columns_keep_their_gates_and_a_failed_task_can_retry`
  proves saved columns, the commit gate, column returns, and retries. It waits for both
  the session and the worktree in the task response before using them.
  `::authorization_starts_one_saved_workflow_without_a_source_connection` proves worker execution without a local goal.


- The parser accepts the two shipped documents and refuses a document with
  no `workflow` line, a duplicate column id, a repeated key, a blank,
  duplicated or unknown rank in a `ranks:` list, an unknown gate, or no
  column, each refusal naming its line
  (`workflow.rs::the_shipped_develop_review_merge_document_parses`,
  `::the_shipped_develop_review_pr_document_parses`,
  `::a_document_with_no_workflow_line_is_refused_naming_its_line`,
  `::a_duplicate_column_id_is_refused_naming_its_line`,
  `::a_repeated_key_is_refused_naming_its_line`,
  `::an_unknown_rank_in_the_ranks_list_is_refused_naming_its_line`,
  `::a_blank_ranks_list_is_refused_naming_its_line`,
  `::a_duplicate_rank_in_the_ranks_list_is_refused_naming_its_line`,
  `::an_unknown_gate_is_refused_naming_its_line`,
  `::a_document_with_no_column_is_refused`,
  `::blank_lines_and_indentation_are_ignored`).
- A `session:` key names an earlier column. The parser refuses a value that
  names no earlier column, a column with a `session:` key of its own, a
  repeat of the key, and `ranks:` with `session:` in one column, each
  naming its line
  (`workflow.rs::a_session_key_names_an_earlier_column`,
  `::a_session_key_that_names_no_earlier_column_is_refused_naming_its_line`,
  `::a_session_key_naming_a_column_with_a_session_is_refused_naming_its_line`,
  `::ranks_and_session_in_one_column_are_refused_in_either_order`,
  `::a_repeated_session_key_is_refused_naming_its_line`,
  `workflows.rs::the_parse_route_refuses_each_bad_session_key_naming_its_line`).
- The `session` value reaches the workflow routes, the parse route, the
  goal snapshot and the task snapshot
  (`workflows.rs::a_session_key_reaches_the_parse_route_the_catalog_and_the_goal_snapshot`,
  `remote_tasks.rs::a_remote_task_keeps_the_session_key_of_its_columns`).
- The orchestrator briefing line of a column with a session ends with
  `Session: <column id>.`
  (`prompts.rs::a_column_with_a_session_ends_its_briefing_line_with_the_session`).
- A `ranks:` list's order makes no difference to the capability band it
  defines, and `rank:` is not read as a compatibility alias for it
  (`workflow.rs::rank_order_in_the_ranks_list_does_not_matter`,
  `::a_rank_key_is_not_a_compatibility_alias_for_ranks`).
- `request-merged` is spelled with a hyphen in the document and
  `request_merged` on the wire
  (`workflow.rs::request_merged_is_spelled_with_a_hyphen_in_the_document_and_an_underscore_on_the_wire`).
- A fresh database holds both shipped workflows on their shipped text, and a
  reopen reseeds no row the database holds
  (`store.rs::a_fresh_database_is_seeded_with_every_shipped_workflow_on_its_own_text`,
  `::a_reopen_reseeds_no_workflow_row_the_database_already_holds`).
- A built-in is reset and never deleted; a workflow of the user's own is
  deleted and never reset
  (`store.rs::workflow_crud_and_the_two_refusals_that_tell_them_apart`).
- A save that names an unknown skill, or the orchestrator's skill, or the
  reviewer pull request session's skill, is refused and names the skill;
  `pr-babysit` is allowed
  (`store.rs::a_workflow_save_refuses_an_unknown_skill_naming_it`,
  `::a_workflow_save_refuses_the_orchestrators_skill_and_the_reviewer_sessions_skill`).
- Every route round-trips through the daemon and emits one fat event per
  write; the parse route answers the steps of a good document and the line
  of a bad one
  (`tests/it/workflows.rs::every_route_round_trips_and_emits_one_fat_event_per_write`,
  `::the_parse_route_answers_the_steps_of_a_good_document_and_the_line_of_a_bad_one`,
  `::a_missing_workflow_is_a_404_naming_workflow_not_found`,
  `::a_taken_name_is_a_409_and_a_built_in_refuses_delete_and_a_user_one_refuses_reset`,
  `::resetting_a_built_in_drops_the_override`).
- A pull request operation runs on one fixed column and on no workflow of
  the catalog: the catalog lists neither operation name, a create under
  either name is refused, no goal or repository default names either, each
  operation's task snapshots its fixed column, and the upgrade drops both
  rows (`defaults.rs::each_pr_operation_runs_one_fixed_column_and_no_shipped_workflow`,
  `store.rs::pull_request_operations_run_on_no_workflow_of_the_catalog`,
  `::the_upgrade_drops_both_pull_request_operation_workflows`,
  `tests/it/workflows.rs::the_catalog_holds_no_pull_request_operation_workflow`).
- The last column of each shipped workflow has `session: develop` and no
  ranks, and a task of either runs with two agents and two sessions, in
  which a return from `review` continues the develop session, `merge`
  lands in it and `pr` keeps the request in it
  (`defaults.rs::shipped_workflow_rank_bands_match_the_catalog_contract`,
  `workflow_steps.rs::a_task_walks_develop_review_merge_with_one_agent_per_column`,
  `workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`).
- Every shipped workflow parses, stages shipped skills, and carries its
  approved rank bands. The `merge` skill passes the shipped-skill tests:
  named once, describes itself, STE, within its cap, lands in order and merges
  no request itself
  (`defaults.rs::every_shipped_workflow_parses_and_stages_shipped_skills`,
  `::shipped_workflow_rank_bands_match_the_catalog_contract`,
  `skill_tests/template.rs::every_shipped_skill_is_named_once_and_describes_itself`,
  `::skill_size_caps_hold`,
  `::every_skill_text_is_simplified_technical_english`,
  `skill_tests/operate.rs::the_merge_skill_lands_in_order_and_no_skill_merges_a_request_itself`,
  `::a_late_squash_keeps_what_another_landing_put_on_the_base_branch`,
  `::only_conflict_resolution_states_how_a_conflict_is_resolved`).
- A goal created with no workflow takes its first repository's default and
  snapshots its columns; a repository's default changes no existing goal
  (`store.rs::a_goal_created_with_no_workflow_takes_its_first_repositorys_default`,
  `workflow_steps.rs::a_goal_takes_the_repository_default_and_snapshots_its_workflow`,
  `repositories.rs::a_repository_defaults_new_goals_without_changing_existing_ones`,
  `plan_finalize.rs::a_goal_created_without_a_workflow_runs_its_first_repositorys_default`).
- A staffing names the goal's columns once each, inherits skills, refuses an
  unknown or doubled column by name, may leave columns for later while the
  goal is planned, and is refused by name once the goal is active; an edit
  replaces the whole staffing and keeps the row and the sessions of an
  agent already on its column
  (`store.rs::a_staffing_names_the_goals_columns_once_each_and_may_leave_some_for_later`,
  `::an_edit_replaces_the_whole_column_staffing`,
  `tools.rs::a_workflow_task_staffs_one_agent_for_each_column`).
- A plan with a task that has an unstaffed column is refused by the column's
  name, and so is the retry of such a task; a runnable task the scheduler
  finds unstaffed fails before it starts, naming the column, and an active
  goal refuses the create or the edit that would leave one
  (`plan_finalize.rs::finalize_refuses_a_task_with_an_unstaffed_column_by_name_until_it_is_staffed`,
  `workflow_steps.rs::a_retry_refuses_a_task_with_an_unstaffed_column_by_name`,
  `::a_runnable_task_with_an_unstaffed_column_fails_before_it_starts`).
- Repository defaults, immutable snapshots, deletion protection and
  `pr-babysit` work together
  (`store.rs::workflow_snapshots_keep_their_columns_and_references_prevent_deletion`).
- A workflow a repository names stays blocked regardless of status; a
  workflow only a goal names is freed for deletion the moment that goal ends
  (`store.rs::a_workflow_named_only_by_a_terminal_goal_can_be_deleted`,
  `tests/it/workflows.rs::a_workflow_is_freed_for_deletion_once_the_goal_naming_it_ends`).
- A session on a staffed agent reports that agent's column as its `step`,
  an orchestrator session reports none, and the listing's own JSON carries
  no such field
  (`workflow_steps.rs::a_sessions_step_is_its_staffed_agents_column`).
- A task walks forward, returns for changes, and finishes through its gates
  on one worktree. Each move records both columns and its reason, and
  finishing stops every agent
  (`workflow_steps.rs::a_task_walks_develop_review_merge_with_one_agent_per_column`).
- A return to a column is briefed on the agent that return addresses, even
  where a step call moves the task again while the reconciliation pass that
  reads it is still running
  (`prompts.rs::a_return_and_a_nudge_assemble_word_for_word`).
- A first-column failure records the reason, and a retry reuses the first
  agent with a retry briefing; a retry after an edit of the agent's pin runs
  a new session on that pin and keeps the old one
  (`workflow_steps.rs::a_first_column_failure_retries_on_develop_with_the_same_session`,
  `resume.rs::a_retry_after_a_staffing_edit_starts_a_new_session_on_the_new_pin`).
- Another column and the orchestrator receive 403
  (`workflow_steps.rs::another_column_and_the_orchestrator_cannot_move_a_step`).
- Rule 15: a column with `session:` takes no agent, and the routes refuse
  one naming the column. The named column's agent holds both columns'
  skills once each, explicit skills replace its own column's alone, the
  column counts as staffed and the plan finalizes
  (`workflow_steps.rs::a_column_with_a_session_takes_no_agent_and_its_skills_join_the_named_columns_agent`,
  `tasks.rs::unstaffed_columns_are_named_in_column_order`).
- Rule 15: the task enters the column in the named column's session and
  starts no other. The briefing names the column's skills. The session's
  step calls and its `merged` gate work in both columns, and each other
  column gets 403
  (`workflow_steps.rs::a_column_with_a_session_runs_in_the_session_of_the_named_columns_agent`,
  `prompts.rs::a_step_briefing_names_the_skills_of_its_column`).
- Rule 15: a post to the column reaches the shared session, a dead shared
  session is relaunched in its conversation and nudged on the column, and a
  model switch made in the column applies in both columns
  (`workflow_steps.rs::a_post_to_a_column_with_a_session_reaches_the_shared_session`,
  `resume.rs::the_scheduler_relaunches_the_shared_session_on_its_shared_column`,
  `workflow_steps.rs::a_switch_of_the_shared_session_applies_in_each_of_its_columns`).
- The agent seat text states the stop rule once, and no skill repeats it
  (`defaults.rs::the_agent_seat_text_moves_the_task_with_the_two_step_calls`,
  `::each_rule_is_stated_in_exactly_one_briefing`).
- Only the current column is nudged, and cancellation stops all task agents
  (`workflow_steps.rs::only_the_current_column_is_nudged_and_idle_columns_raise_no_attention`).
- The `complete_step` that finishes a task and the first column's
  `fail_step` return inside the agent's turn. The agent is killed once that
  turn stops, and a finished task's worktree goes after it
  (`workflow_steps.rs::a_finishing_step_call_lets_the_turn_end_before_the_kill`,
  `::a_first_column_failure_lets_the_turn_end_before_the_kill`). The
  worktree stays until an agent slow to honour its kill exits
  (`workflow_steps.rs::a_finished_tasks_worktree_waits_for_its_agent_to_exit`).
- A turn that does not stop is killed when `Timeouts::turn_end_grace` runs
  out, and an agent with no running turn is killed at once
  (`workflow_steps.rs::a_turn_that_does_not_stop_is_killed_when_the_grace_runs_out`,
  `::an_agent_with_no_running_turn_is_killed_at_once`).
- A user's cancel of a task or a goal kills a running turn at once
  (`workflow_steps.rs::a_cancelled_task_kills_its_running_turn_at_once`,
  `::a_cancelled_goal_kills_its_running_turn_at_once`).
- A failed prompt hand-off retains its delivery and retries once
  (`workflow_steps.rs::a_step_briefing_survives_a_closed_prompt_channel`).
- A pass behind a completion leaves the next column's briefing to that
  column's agent
  (`workflow_steps.rs::a_pass_behind_a_completion_hands_the_next_entry_to_nobody`).
- A push gate reads the remote tip, and a request gate reads the forge at
  each call
  (`workflow_steps.rs::the_push_gate_requires_the_current_tip_on_the_remote`,
  `::a_step_agent_opens_its_request_and_completion_reads_the_forge_now`).
- A task whose work is on the base passes the commit gate and the request
  gate with `no_change`, which a commit past the base or a dirty worktree
  refuses; a plain refused commit gate names `no_change`
  (`workflow_steps.rs::a_task_with_its_work_on_the_base_passes_the_commit_gate_with_no_change`,
  `::no_change_is_refused_with_a_commit_past_the_base_or_a_dirty_worktree`,
  `::the_request_gate_passes_with_no_change_and_no_request`).
- A merge gate fetches the remote base before it accepts the merge commit and
  task branch. A failed fetch logs a warning and uses the current remote-base
  ref. A refused gate tells the agent to push `HEAD:<base>` and retry
  (`workflow_steps.rs::a_merge_gate_requires_the_commit_on_the_fetched_remote_base`,
  `::a_merge_gate_uses_the_current_remote_base_when_fetch_fails`).
- The `pr` column opens and keeps one request. Its agent gets comments and
  failed checks once, uses daemon readiness, enforces the merge gate, and cleans up
  after a merge. A close ends nothing. The daemon finishes the task when its
  agent falls quiet after merge news
  (`workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`,
  `::a_close_is_told_to_the_pr_agent_and_finishes_nothing`,
  `::a_quiet_pr_agent_is_finished_after_the_merge`).
- A merged request column advances to a later column after its agent falls
  quiet, and keeps the task, worktree and request until later work finishes
  (`workflow_pull_request.rs::a_quiet_pr_agent_advances_to_the_column_after_the_merge`).
- A task on its upstream branches walks develop and review while the upstream request is open. Its request
  column starts no agent until the upstream finishes, then takes the base branch in, and the request diff holds
  only its own change
  (`stacked_dependencies.rs::the_request_column_waits_for_every_upstream_and_then_takes_the_base_in`).
- Any column can fail the task, and usage and facts name its column
  (`workflow_steps.rs::any_column_can_fail_the_task_and_usage_and_facts_name_the_column`,
  `store.rs::a_tasks_usage_groups_every_session_of_an_agent_together`).
- The orchestrator sees each column, and agents load their assigned models
  and skill documents
  (`workflow_steps.rs::the_orchestrator_reads_the_workflow_and_agents_load_their_own_skills`).
- OpenAPI exposes both step routes, their responses, every workflow field —
  `WorkflowStepDto.ranks` as a `ModelRank` array, and no `rank` field at all
  — and nothing of a landing, an author, a reviewer or a pick
  (`workflow_steps.rs::openapi_describes_the_step_routes_and_workflow_fields`).
- Invalid stored skills, ranks and gates return errors without panics or
  step changes
  (`store.rs::invalid_stored_column_skills_refuse_staffing_without_writing_a_task`,
  `workflow_steps.rs::an_invalid_stored_gate_refuses_completion_without_moving_the_task`,
  `::invalid_stored_columns_return_goal_errors`).
- The orchestrator briefing names the workflow and one line per column
  (`prompts.rs::the_orchestrator_is_briefed_with_the_workflow_and_its_columns`,
  `defaults.rs::the_orchestrator_briefing_names_the_workflow_and_its_columns`).
- Step moves accept adjacent columns only, and an agent finishes or fails
  its task (`state_machine.rs::step_moves_only_reach_adjacent_columns`,
  `::an_agent_finishes_work_or_fails_an_unfinished_task`).
- Default texts meet their caps and STE, and builders fill every declared
  placeholder
  (`defaults.rs::size_caps_hold`, `::every_default_text_is_simplified_technical_english`,
  `prompts.rs::every_allowed_placeholder_is_one_a_briefing_fills_in`).


- Conflict-only work precedes pending checks and permits resolution commits:
  `skill_tests/operate.rs::the_pr_babysit_skill_handles_conflicts_before_pending_checks`.
- The skill names no Ariadne word, and each rule it gave up has its owner in the `pr-babysit` supplement of the agent seat and of the keeper seat:
  `skill_tests/operate.rs::the_pr_babysit_skill_opens_the_request_and_ends_on_the_merge_or_the_close`,
  `defaults.rs::a_supplement_is_picked_by_its_skill_and_its_seat`.

## Sources

`crates/ariadne-core/src/workflow.rs` (`Workflow`, `WorkflowStep`, `StepGate`,
`WorkflowParseError`, `parse`), `crates/ariadne-core/src/state_machine.rs`,
`crates/ariadne-store/workflows/` (the shipped documents),
`crates/ariadne-store/src/pr_operations.rs`,
`crates/ariadne-store/skills/merge/SKILL.md`,
`crates/ariadne-store/skills/pr-babysit/SKILL.md`,
`crates/ariadne-store/src/workflows.rs`, `crates/ariadne-store/src/defaults.rs`
(`BUILTIN_WORKFLOWS`, `DEFAULT_WORKFLOW`, `PULL_REQUEST_WORKFLOW`,
`default_workflow_document`), `crates/ariadne-store/src/entities.rs`
(`Workflow`, `GoalStep`, `TaskAgent`), `crates/ariadne-store/src/tasks.rs`
(`check_workflow_staffing`, `unstaffed_columns`),
`crates/ariadne-store/src/task_agents.rs`, `crates/ariadne-store/src/goals.rs`
(`goal_workflow`), `crates/ariadne-api/src/workflows.rs`,
`crates/ariadne-api/src/tasks.rs` (`AgentAssignment`),
`crates/ariadne-daemon/src/http/workflows.rs`,
`crates/ariadne-daemon/src/http/steps.rs`,
`crates/ariadne-daemon/src/http/channel.rs` (`open_pull_request`),
`crates/ariadne-daemon/src/scheduler/tasks.rs`,
`crates/ariadne-daemon/src/scheduler/pull_requests.rs`,
`crates/ariadne-daemon/src/launcher.rs`,
`crates/ariadne-cli/src/commands/doctor/checks.rs`,
`crates/ariadne-daemon/src/agents/prompts.rs`,
`crates/ariadne-store/migrations/0001_init.sql`.

For Ariadne, only main requires linear history. Merge main into published PR branches and push normally.
Never rebase published Ariadne PR commits. Never force-push main.
Require GitHub CI on the current PR head before a GitHub squash merge.
Other repositories retain their explicit direct-landing and PR policies.
