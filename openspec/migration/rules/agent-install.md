# Rules of agent-install

Each row maps a rule of `specs/043-agent-install.md` to the requirements of
`openspec/specs/agent-install/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Registry agent by install only<br>No search of PATH for registry agents<br>Program on PATH as a registry agent |
| 2 | Custom entry as an agent<br>Custom entry with a registry id<br>Program of a custom entry |
| 3 | Skipped entries of the index<br>Second entry with one id<br>Other entries of the index<br>Unknown keys of an entry |
| 4 | Refused program of an entry<br>Install of a refused entry |
| 5 | Agent that left the index<br>Start of an agent that left the index |
| 6 | Choice of a kind<br>Kind and the runners of the machine<br>Target without archive or cmd |
| 7 | Entry with no kind<br>Install of an entry with no kind |
| 8 | Platform keys<br>Test for a musl system<br>Targets of a musl system |
| 9 | Temporary install directory<br>Name of a passed install<br>Failed install directory<br>No dependency on the temporary name |
| 10 | Temporary directories at startup<br>Unrecorded version directories at startup |
| 11 | HTTPS downloads<br>Check of each redirect<br>Redirect to another scheme<br>Redirect limit |
| 12 | Archive size limit |
| 13 | Stalled download<br>No other download time limit |
| 14 | Checksum of a target<br>Checksum mismatch<br>Target without a checksum |
| 15 | Archive format by URL<br>Raw binary download |
| 16 | Extraction inside the temporary directory<br>Unsafe archive<br>Other archive items |
| 17 | Extracted size limit<br>Size count of a tar archive<br>Sparse items<br>Memory limits of an archive |
| 18 | Program of a target<br>Unsafe cmd<br>cmd with no file<br>Execute permission of the program |
| 19 | Runner of an npx package<br>Runner of a uvx package<br>No change to global packages<br>Exact version of a package |
| 20 | Search for a runner<br>Missing Node.js or npm<br>Missing uv |
| 21 | Program of a package<br>Package with several programs<br>Package with no program<br>No program table |
| 22 | Time limit of a runner<br>Cause of a failed runner<br>Install scripts of npm packages |
| 23 | Start of an installed program<br>No download at a start<br>No package runner at a start<br>Interpreter of a program |
| 24 | Environment of a process<br>Variables that Ariadne sets |
| 25 | Launch of an agent with no record<br>Missing files of an installed agent |
| 26 | Record of installed agents |
| 27 | Agent version of a session<br>Write of the agent version<br>Agent version of a custom entry |
| 28 | Record of the synced set |
| 29 | Operation on a user command<br>No operation from other events<br>Sync of the user's command |
| 30 | One operation for each agent<br>Operations of different agents<br>Operations at a daemon stop<br>No resumed operation<br>Wait of a stop for operations<br>Operation that starts during a stop |
| 31 | Probe at the end of an install<br>Record before the install probe<br>Rejected first probe<br>Reason of a rejected first probe<br>Stop during the install probe |
| 32 | Upgrade beside the old version<br>Pass of an upgrade probe<br>Record of a passed upgrade<br>Version after a passed upgrade<br>Failed upgrade probe<br>Record after a failed upgrade<br>Operation of a failed upgrade |
| 33 | Session through an upgrade<br>Removal of an old version directory<br>Lock of a launch and a deletion |
| 34 | Install route<br>Answer of the install route<br>Install of an installed version<br>No work for an installed version<br>Install of missing files |
| 35 | Upgrade route<br>Answer of the upgrade route |
| 36 | Uninstall route<br>Answer of the uninstall route<br>Settings after an uninstall<br>Uninstall of a replaced agent |
| 37 | Error envelope of agent refusals<br>Unknown agent<br>Agent that is not installed<br>Operation on a custom id<br>Install over an older version<br>Upgrade of the newest version<br>Busy agent<br>Agent in use<br>Operation on a managed host<br>Fault after an accepted operation |
| 38 | Order of the agent list<br>List of a refresh |
| 39 | not_installed status<br>Fields of an agent that is not installed |
| 40 | New fields of AcpAgentDto<br>Fields of a custom entry |
| 41 | Fields of AgentOperationDto<br>Bytes of an operation<br>Total bytes with no length<br>Operation after a success<br>Operation after a failure |
| 41a | Record of an answer with no operation<br>Reread around an operation |
| 42 | Newer version<br>Refresh of the index<br>Upgrade version at a refresh<br>Probes of a refresh<br>No install in a refresh<br>Ranking after a refresh |
| 43 | acp_agent_updated event<br>Rate of download progress events |
| 44 | Agents that lists and pins know<br>Flags of an agent |
| 45 | Install routes in OpenAPI |
| 46 | Install command<br>Upgrade command<br>Uninstall command<br>Follow of an operation on the CLI<br>Progress on a terminal<br>Cause of a failed agent command<br>Exit of a failed agent command |
| 47 | Columns of agent ls<br>Available agents on the CLI<br>Agents of a CLI refresh |
| 48 | Local-only agent commands<br>Refusal of a host for agent commands |
| 49 | Doctor on pinned agents<br>Doctor with no ready agent |
| 50 | Tabs of the Agents page<br>No tab for a missing agent<br>Named missing agents on the page |
| 51 | Add agent dialog<br>Row with no kind<br>Reason of a disabled Install<br>Tab of an installed agent<br>Uninstall confirmation<br>Target of the page writes<br>Update mark of a tab |
| 52 | Running operation on the page<br>Controls during an operation<br>Failed operation on the page<br>Version on each host<br>Agent events on the page<br>Flags and models after an operation |
| 53 | Set route of a host<br>Content of the source set<br>Entry of a set agent |
| 54 | Check of a whole set<br>Refused set<br>No change by a refused set<br>Accepted set<br>Answer of an accepted set<br>Work of an accepted set |
| 55 | Equal registry agents<br>Install of a missing set agent<br>Version move of a set agent<br>Removal of an agent outside the set<br>Custom entry of a host |
| 56 | Status route of a set<br>States of a set agent<br>Status with no saved set |
| 57 | Search for a missing runner<br>Install of a blocked agent<br>Retry of failed agents by a new set<br>Set work after a host start |
| 57a | Last saved set<br>Order of saved sets<br>Running operation that a new set keeps<br>Running operation that a new set stops<br>Work of the new set after a stop<br>Record write under the set lock<br>Late result of an old set<br>Directory of a late result<br>Removal that a new set ends<br>Agent that a new set lacks<br>Status after an accepted set<br>Pending agent of a new set |
| 58 | Order of the set push<br>Set push on a record change<br>Digest item of the set<br>Host with no saved set in the digest<br>Empty set |
| 59 | Status read of the source<br>Status in the host sync<br>Pending agent in the sync<br>Failed agent in the sync<br>Retry of a failed agent<br>Set push while an agent fails<br>Failed agents in the sync error<br>Agent that fails while a push waits<br>Blocked agent in the sync<br>Host state with a blocked agent<br>Other agent states in the sync<br>Older host and the set<br>Other pushes to an older host |
| 60 | Managed host<br>Managed state at a start<br>Refusals of a managed host<br>Host without a source |
| 60a | Unmanaged host owns its agents<br>Deletion of the saved set<br>Work of a deleted set<br>Requests that keep the set<br>Host with no saved set<br>Digest after a deleted set<br>Source push after a local change<br>Source versions after a local change |
| 61 | No ACP agent package in setup<br>Kept parts of setup<br>Sync installs the agents |
| 62 | Selected agents of setup<br>Title of the preparation step<br>Install of what an agent lacks<br>Kind of the preparation<br>Preparation with nothing to install |
| 63 | Agents of an inspection<br>on_this_machine<br>Agent already present<br>Agent that setup installs<br>Manual agent |
| 64 | Upgrades of an update<br>Agent packages of an earlier setup |
| Compatibility | The set is not a portable setting<br>Agent that ran from PATH |
