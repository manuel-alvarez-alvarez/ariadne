# Rules of agent-launch

Each row maps a rule of `specs/007-agent-cli-adapters.md` to the requirements of
`openspec/specs/agent-launch/spec.md` that hold it. The main requirement of
the rule comes first. `Introduction` is the text before the first heading.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Introduction | Command of a launch<br>Launch as a child of the daemon<br>Launch file drives the runtime |
| 1 | Agents of the registry<br>Fields of a registry agent<br>Program on the path<br>Listing order and source<br>Icon of a listed agent<br>Icon proxy of an agent<br>Checks of a proxied icon<br>Isolation of a proxied icon<br>Vendored index snapshot |
| 2 | Id of a configured entry<br>Configured entry that replaces an installed agent<br>First holder of a taken id<br>Rejected configured entry<br>Rejected entry never probed<br>Rejected entry never answering<br>Skipped index entry |
| 3 | Probe of every agent<br>Cached measures of a probe<br>Catalog of an agent<br>Stored catalog by command and version<br>Session at a daemon start<br>Repaired catalog<br>Agent with no version<br>Unreadable kept catalog<br>No download at startup<br>Index used at startup<br>Refresh download<br>No install on refresh<br>Default registry URL<br>Bound of the download<br>Stored index<br>Replaced stored index<br>Warning of a failed or refused download<br>Index kept after a failed download<br>Probe after a failed download<br>List of a refresh<br>Replaced cache snapshot<br>Closed probe session<br>No prompt in discovery<br>Time limit of a probe<br>Rejected timed-out probe<br>Kept catalog of a timed-out probe<br>Replacement of offered models |
| 4 | Ready agent<br>Rejected agent |
| 5 | Degraded agent flags |
| 6 | Listed models<br>No models of a rejected agent |
| 7 | Extra flags of an agent<br>Listed agent flags<br>Replaced flags<br>Unknown agent refused by name |
| 8 | Command of a launch<br>Flags read on every launch<br>No flag of the launch |
| 9 | Model told to the agent<br>Effort told to the agent<br>Pin from the session row |
| 10 | Session context in the environment<br>Working directory of a launch<br>Codex full-access mode<br>Codex question feature<br>Given Codex configuration<br>Codex settings of the process only<br>OpenCode process setting<br>MCP entry of the OpenCode setting<br>One launch plan for spawn and resume<br>No OpenCode setting for other agents<br>OpenCode setting of the process only<br>Context of a pull-request session |
| 11 | Fresh launch id for each process<br>Launch id told before the process |
| 12 | Launch file of a staffed launch<br>Model and effort that must land<br>MCP server of a launch<br>Runtime sends the file<br>OpenCode setting from the launch record |
| 13 | First prompt of an orchestrator spawn<br>No initial prompt of a column agent<br>Column prompt after the spawn<br>Session named by a resume<br>Instruction of a resume<br>Resume with an empty instruction |
| 14 | No size limit of a briefing<br>Briefing never on a command line |
| 15 | Skills folder of a run directory<br>No own skills copy<br>Skills symlink on macOS and Linux<br>Skills folder on Windows<br>Skill paths in the system prompt<br>Open of any linked skill<br>Live skills link<br>Replaced link on a second launch |
| 16 | Resume gate on discovery<br>No process for a refused resume |
| 17 | No revive without an agent session id<br>Fresh spawn after a session with no agent id<br>No revive for a cancelled goal<br>Revive for a completed goal<br>Revive of the same row |
| 18 | No compaction request<br>No compaction listener<br>Work after a compaction |
| Known gap | Discovery at a daemon start |
