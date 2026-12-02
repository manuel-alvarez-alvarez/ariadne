# Prompt audit: public summary

This is the public summary of an audit of every agent-facing text of Ariadne.
It covers the sessions created from 2026-11-25 to 2026-12-02. The full report
holds session ids and session text, so it stays outside Git.

## Question

For each prompt, nudge, skill and tool description, do the sessions of one
week show that it works, that it fails, or nothing?

## Method

1. List each agent-facing text with its path:
   - the seat texts, briefings and nudges in
     `crates/ariadne-store/src/defaults.rs`
   - the session rules in `crates/ariadne-cli/src/commands/mcp.rs`
   - the tool descriptions in `crates/ariadne-cli/src/commands/mcp/tools.rs`
   - the skills and supplements under `crates/ariadne-store/`
   - the column descriptions in `crates/ariadne-store/workflows/`
   - the texts the daemon builds: briefings, attention lines, pull request
     news, the handoff, posts and refusals
2. Read every session and event of the week through `GET` requests to the
   local daemon. Read tasks and transitions with read-only SQL. Read the
   scheduler log lines in `telemetry.db`.
3. Count the signals for each seat and each ACP agent: typed prompts, nudges,
   stall flags, relaunches, switches, questions and review rejections.
4. Read each session with a signal, and each task with three or more review
   rounds.
5. Read a sample of 40 sessions with no signal. Measure each rule over all
   sessions.
6. Check each finding against the raw events or the code on main
   `a6ef5b4a`. Judge each session against the text of its date.

## Counts

| Item | Claude | Codex | Total |
|---|---|---|---|
| Sessions | 250 | 195 | 445 |
| Orchestrator sessions | 22 | 4 | 26 |
| Develop, review, pr and merge sessions | 211 | 120 | 331 |
| Pull request reviewer sessions | 13 | 71 | 84 |
| Keeper sessions | 4 | 0 | 4 |
| Typed console prompts | 32 | 27 | 59 |
| Nudges | 10 | 7 | 17 |
| Stall flags | 3 | 4 | 7 |
| Relaunches | 0 | 2 | 2 |
| Questions with the question tool | 192 | 15 | 207 |

- Switches: 15. The orchestrator or the user requested 6. The daemon made 9
  when a Claude model ran out, all to Codex.
- Review rejections: 121 on 75 tasks.
  - 106 valid.
  - 14 late: the finding was there at an earlier reviewed revision.
  - 1 not valid.
- Tasks with three or more review rounds: 33.
- Verdicts on 96 texts and rules: 52 work, 33 fail, 11 have no evidence.
  A text fails where a finding rests on it, in Claude or in Codex. Each
  text that fails names at least one finding.

### Typed prompts by cause

| Cause | Claude | Codex |
|---|---|---|
| The agent stopped without the call that ends its turn | 0 | 8 |
| The user corrects quality or direction | 7 | 2 |
| The user adds scope or information | 14 | 0 |
| Environment or daemon failure | 7 | 11 |
| The user asks for status | 1 | 2 |
| The agent obeyed a stop rule and the user overrode it | 2 | 4 |
| Other | 1 | 0 |

## Findings

Each line gives the finding, the text it rests on, and whether main still
has the cause. All 26 are still on main.

- PA-01: Claude Sonnet and Haiku call a deferred Ariadne tool without its
  schema and guess the keys (79 refused calls). Session rule on tool search;
  "the report" in the seat text and the merge supplement.
- PA-02: Codex orchestrators end the turn after each answered question.
  Orchestration skill step 2 "then stop and wait for the answer" and the ask
  rule "Then end the turn."
- PA-03: Codex task agents end a turn with a progress note or a status post,
  and no step call, so the task stalls. Agent seat text.
- PA-04: Reviewers return on the first finding with criteria not judged, so
  findings come late. `code-review` step 8 "A criterion you did not judge
  fails."
- PA-05: Findings are fixed one instance at a time. `code-review` step 7
  sibling search; no matching rule in `coding`.
- PA-06: Develop sends spec rules whose cited tests do not exist or do not
  assert them. `coding` step 7.
- PA-07: Develop passes work with a gap it named itself. `coding` step 6 and
  the "open concern" field of `complete_step`.
- PA-08: Checks scoped to the changed files miss what the change breaks.
  `code-review` step 4 and `coding` step 8.
- PA-09: The merge squash can lose the branch's work when the commit is
  refused. `merge` step 3.
- PA-10: A model switch can cut the return report or send no turn. The
  handoff fold, the switch briefing and the `switch_session` description.
- PA-11: Agents of a task with no goal are told to post to an orchestrator
  that does not exist. Agent seat text.
- PA-12: The nudge reaches pull request agents that wait for news, and Claude
  replies to it. AGENT_RESUME and its daemon gate.
- PA-13: Claude pull request agents poll a push that the harness moved to the
  background. The check rule covers checks, not pushes.
- PA-14: Claude Sonnet commits carry a `Co-Authored-By` trailer. The session
  rule loses to the client's own attribution instruction.
- PA-15: The 15-line cap of the column report conflicts with one verdict line
  per criterion. `complete_step` description and `code-review` step 8.
- PA-16: `unanswered_only` hides threads the agent answered but did not fix.
  `pr-babysit` agent supplement and the `list_comments` description.
- PA-17: Stop rules that the user overrode, and an attempt count that crosses
  a switch. Agent seat text and `pr-babysit`.
- PA-18: Agents narrate progress in turn text. Session rule on turn text.
- PA-19: Review diffs differ from the forge diff: five path refusals and
  three line refusals. The reviewer skill lacks a recovery instruction.
  Refresh forge paths and hunks before retrying; the exact source cause
  remains unproved.
- PA-20: The exhausted switch notice can reach an orchestrator that is out of
  quota too. EXHAUSTED_SWITCH_NOTICE delivery.
- PA-21: Orchestrators answer posts that ask nothing. The post text.
- PA-22: Orchestrators answer some agent questions themselves. Orchestration
  supplement.
- PA-23: A Codex merge did not update the primary checkout. Agent seat text
  against the merge supplement.
- PA-24: The check rule names no vitest failures-only flag. Check rule.
- PA-25: A replan in an active goal starts a task before the user's yes.
  Orchestration supplement.
- PA-26: Pull request reviewers skip the quiet round when nothing is new.
  `pr-reviewer` supplement and the `submit_review` description.

## Candidate fix tasks, ranked

1. Answers and turn ends for Codex: PA-02, PA-03.
2. Review covers every criterion in one round: PA-04, PA-05, PA-08.
3. Name the field of each step call: PA-01.
4. Switch handoff and same-agent switch: PA-10.
5. Merge squash recovery: PA-09.
6. Develop passes no known gap and checks its citations: PA-06, PA-07.
7. The pull request column waits without noise: PA-12, PA-13, PA-24.
8. Claude attribution trailer: PA-14.
9. Requester of a task with no goal, and the attempt count: PA-11, PA-17,
   PA-23.
10. One owner of the report shape: PA-15.
11. Request threads and review rounds: PA-16, PA-19, PA-26.
12. Orchestrator posts and replans: PA-20, PA-21, PA-22, PA-25.
13. No task now: PA-18. Measure its token cost first.

## Limits

- The week ran many text changes. Each session is judged against the text it
  received, read from its first prompt.
- Claude tool inputs come from later update events, not from the first tool
  event.
- Reviews were mostly Codex terra with a Claude Sonnet author. The review
  model and the pairing cannot be separated.
- The research, documentation, spec-writing, architecture-review and
  conflict-resolution skills ran in no session of the week.
