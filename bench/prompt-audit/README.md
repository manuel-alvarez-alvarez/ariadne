# Prompt audit

This study gives each agent-facing text of Ariadne one verdict from the
sessions of one week: works, fails or no evidence. The texts are the
prompts, nudges, skills, supplements, tool descriptions, column descriptions
and the texts that the daemon builds. The study changes no production
behavior.

[`SUMMARY.md`](SUMMARY.md) gives the method, the counts, one line for each
finding, and the candidate fix tasks. Each finding has a stable `PA-*` id
for a later, separately agreed task.

[`tool-deferral.md`](tool-deferral.md) answers whether the launcher can turn
off the deferral of the Ariadne tools in a Claude session (the second half of
`PA-01`), with the settings that control it and one recommendation.

## Privacy

The full report holds session ids, task ids and quotes of session text. It
stays outside Git, in `~/ariadne-audits/prompt-audit-2026-12-02/`. Only the
aggregate summary enters Git. Never commit a session id, a task id, a raw
event or a quote of session text into this directory.

## Inputs

All inputs are read-only:

- `GET http://127.0.0.1:7676/v1/sessions?all=true&since=2026-11-25T00:00:00Z&limit=200`,
  paged with `next_cursor`.
- `GET http://127.0.0.1:7676/v1/events?session=<id>&limit=200&order=asc`,
  paged with `after=<id>`. The event payload is compressed in the database,
  so read it through HTTP.
- `sqlite3 -readonly ~/.ariadne/ariadne.db` with `SELECT` statements on
  `agent_sessions`, `task_agents`, `tasks` and `task_transitions`.
- `sqlite3 -readonly ~/.ariadne/telemetry.db`, table `log_records`, for the
  nudge, stall-flag, relaunch and switch log lines of
  `ariadne_daemon::scheduler::quiet` and `::auto_switch`.
- The text files on main `a6ef5b4a`, and `git log --since=2026-11-18` for
  the text of each date.

## Definitions

- A nudge is a `user_prompt_submit` event with `prompt_kind` `agent_resume`.
- A typed prompt is a `user_prompt_submit` event with `source` `console`
  and no `prompt_kind`.
- A rejection is a `task_transitions` row from step `review` to step
  `develop`. It is valid, late or not valid:
  - valid: a real defect, new in that round, that develop fixed
  - late: a valid finding on code that was there unchanged at an earlier
    reviewed revision
  - not valid: wrong, out of scope, or an impossible proof
- A text fails where a finding rests on it, in Claude or in Codex.

## Reproduce

1. Copy every session and its events of the window through the routes above
   into a private directory outside the repository.
2. Count the signals for each seat and each ACP agent.
3. Read each session with a signal, and each task with three or more review
   rounds.
4. Read a sample of sessions with no signal, and measure each rule over all
   sessions.
5. Write the private report outside the repository. Copy only the aggregate
   counts and the finding lines into `SUMMARY.md`.

The analysis scripts read private data and write private output, so they
stay with the private report.

## Checks

Run these from the repository root:

```sh
python3 bench/prompt-audit/check.py
git diff --check
```

`check.py` fails on an Ariadne id, an ACP session id, or a relative link
that does not resolve, in any public file of this directory.
