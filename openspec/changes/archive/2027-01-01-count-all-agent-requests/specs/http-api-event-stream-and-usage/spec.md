## ADDED Requirements

### Requirement: Compaction requests of Claude Code
A Claude Code launch SHALL also count each answered model call in
`<slug>/<id>/subagents/model-calls/calls.jsonl.record`, where Claude Code writes
the requests that compact the conversation. Each call SHALL count once, with the
counters of "Claude requests", at the price of the model that it was sent to.

#### Scenario: A compacted session
- **WHEN** Claude Code compacts a conversation during a launch
- **THEN** the tokens of the compaction request are in the usage of the launch

#### Scenario: A compaction with no answer
- **WHEN** a compaction is aborted and its record has no usage
- **THEN** it adds nothing

#### Scenario: A compaction of an earlier launch
- **WHEN** a launch resumes a conversation that was compacted before
- **THEN** the earlier compaction is not counted again

### Requirement: Subagents of a Codex session
A Codex launch SHALL also count the rollout of each subagent of its session: each
rollout whose `session_meta` names the session as its `session_id` or its
`parent_thread_id`. The total of the session does not hold their tokens.

#### Scenario: A codex session with a subagent
- **WHEN** a codex session starts a subagent
- **THEN** the usage of the launch is the total of both rollouts, each at the
  price of its own model

#### Scenario: The rollout of another session
- **WHEN** another codex session writes a rollout at the same time
- **THEN** it adds nothing

#### Scenario: A launch that a daemon takes over
- **WHEN** a daemon takes a running codex launch over
- **THEN** the rollout of the session, which names the session too, counts once

#### Scenario: A subagent of an earlier launch
- **WHEN** a launch resumes a session whose earlier launch had a subagent
- **THEN** the tokens of that subagent are not counted again

### Requirement: Reasoning apart from the output
Where the `totalTokens` of a prompt response holds its `thoughtTokens` on top of
its other counters, the fallback SHALL add the `thoughtTokens` to the output.

#### Scenario: Reasoning on top of the output
- **WHEN** a response has a total equal to its other counters and its
  `thoughtTokens` together
- **THEN** the output is `outputTokens` and `thoughtTokens`

#### Scenario: Reasoning inside the output
- **WHEN** a response has a total equal to its other counters without its
  `thoughtTokens`
- **THEN** the output is `outputTokens` alone

## MODIFIED Requirements

### Requirement: Last read at the end of the agent
The transcript of a launch SHALL be read one more time when its agent ends.

#### Scenario: A turn that ends in an error
- **WHEN** a codex or claude turn fails after requests that no poll read
- **THEN** the launch counts those requests

#### Scenario: A late line before the end
- **WHEN** a late line is there when the agent ends
- **THEN** the launch reads it

#### Scenario: A transcript just before the end
- **WHEN** the transcript appears just before the agent ends
- **THEN** it is read then
