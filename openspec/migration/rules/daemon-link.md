# Rules of daemon-link

Each row maps a rule of `specs/041-daemon-link.md` to the requirements of
`openspec/specs/daemon-link/spec.md` that hold it. The main requirement of the
rule comes first. A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Scope | Parts built apart<br>Parts that work alone<br>Discovery of each part<br>Star topology of the link<br>No talk between hosts<br>One-way sync of the link<br>Value of the source<br>No read back from a host<br>Carrier of the link<br>Endpoint of a direct host<br>No new credential for the link<br>Access through the carrier |
| Rules this spec replaces | Replaced rule toward other hosts<br>Replacements in the source alone<br>Replacement of the health check<br>Replacement of the load source<br>Replacement of the followed stream<br>Replacement of the reads after a reconnect<br>Replacement of the worker read<br>Replacement of the full push<br>Replacement of the push after a recovery<br>Replacement of the push on a repository event<br>Replacement of the supporting file check<br>Replacement of the configuration detection<br>Resync on a lagged link stream<br>Close of a lagged link stream |
| 1 | Capability of part A<br>Only additions of part A to the capabilities<br>One read of the protocol for each ready<br>Host without part A |
| 2 | Open of the link stream<br>Unknown parameters on an older host |
| 3 | Frames of a link stream |
| 4 | Source task<br>Legacy task on every link stream |
| 5 | Events that a link stream does not send<br>Tasks of other sources on a link stream |
| 6 | Task entry after a session event<br>Positions of a session entry and its task entry<br>Task write from a frame<br>No task read for a frame |
| 7 | Ring positions<br>Frame id of a ring entry<br>Cursor of the source<br>Cursor of a new worker<br>Cursor across a source restart |
| 8 | Host ring<br>Follow before read of the ring<br>Replay after a resume<br>Link frame of a resume<br>No resume<br>Cursor of the link frame<br>Live entries after the replay<br>No duplicate between replay and live<br>No gap between replay and live<br>No cursor on the opening heartbeat |
| 9 | No source_post in the ring |
| 10 | Batched read when not resumed<br>Ids of the batched read<br>Answer of the batched read<br>Size of the batched read<br>Missing id of the batched read<br>Batched read route in OpenAPI<br>Frames during the batched read<br>Kept frames after the batched read<br>Older snapshot after the batched read |
| 11 | Cursor that only grows<br>Cursor after an applied frame<br>Cursor after a resume<br>Cursor without a resume<br>Cursor of an idle heartbeat<br>Cursor from an idle heartbeat<br>No move to a lower position<br>Cursor of a dropped connection<br>Held snapshots after a failed resume<br>Send under way at a failed resume<br>Obsolete wait at a recovery<br>Holds from frames during the batched read<br>Unreachable flag after a resume<br>Answer of an earlier ready |
| 12 | Load from the link stream<br>Publication of a changed host load<br>Publication of local load |
| 13 | No health check with an open link stream<br>Frame as an answer |
| 14 | Heartbeat of a link stream<br>Silent link stream<br>Forward of a silent ssh host<br>Health checks after a closed link stream |
| 15 | Dispatch of a task event<br>Dispatch of a goal event<br>No other worker of an event |
| 16 | Worker acts on one object<br>No list read on an event |
| 17 | Requests only for due actions<br>Decision from the source store<br>No read to decide |
| 18 | End of a legacy linked goal |
| 19 | No request for a mirrored write |
| 20 | Conflict reads one object<br>Ended linked goal and its end action<br>Snapshot of a conflict read |
| 21 | Pass at each open of the link stream<br>Retry of an unanswered request |
| 22 | Part A alone<br>Client of the part A follower<br>Calls of the part A follower<br>No compression without part B |
| 23 | Agreement on the digest<br>No 404 from the digest route<br>Host without the digest route<br>Digest capability<br>Pusher check of the digest<br>No agreement for the source-side behavior |
| 24 | Client of the part A follower<br>Connection pool of a host<br>Calls through the host client<br>Open connections of the client<br>Client of a changed endpoint<br>No shared client for part B |
| 25 | Accept-Encoding of clients<br>Decoding of a gzip answer |
| 26 | Compressed answers<br>Event streams uncompressed |
| 27 | No Compression on the forward<br>Uncompressed request bodies |
| 28 | Push of an updated repository<br>Pair of the last read |
| 29 | Events that pair again<br>Pairing again<br>Cloned repository in the list<br>Pushes after a new pairing<br>Counts after a new pairing |
| 30 | One scan for each daemon<br>Stamps of the scan<br>Content reads of the scan |
| 31 | Queue of a changed skill<br>Queue of a changed config file<br>Queue of an agent flag write<br>Scan with no change<br>No content read with no change |
| 32 | Digest route<br>ETag of the digest<br>Unchanged digest<br>Digest route in OpenAPI<br>Unknown digest format |
| 33 | Digest of a skill<br>Digest of a default built-in skill<br>Digest of a workflow<br>Digest of a repository<br>Digest of a learned permission<br>Digest of the AI settings<br>Digest of a model rank<br>Digest of a disabled model<br>Model keys only where the setting is<br>Digest of a dashboard<br>Digest of the tunnel switch<br>Digest of an AI gateway<br>Digest of coding models<br>Coding models key of each gateway<br>Digest of the decision model item<br>Digest of the installed agents<br>Set that the host digests<br>No installed set key<br>Digest of the configuration<br>Values left out of the configuration digest<br>Host edit of a managed value<br>Record of the managed values<br>Configuration key before a body<br>Metadata of a skipped agent<br>Skipped agent in the digest<br>Skipped agent that becomes available<br>Skipped agents with a worker mapping in status<br>Configuration status on a new connection<br>Push of a skipped command that the source no longer names<br>Push of an explicit path on a skipped agent<br>Status read after a failed first digest scan<br>Transfer after a failed restart<br>Form of a digest<br>Digest of all items |
| 34 | Source digest map<br>Source digest of the configuration<br>Push of a differing item<br>Key that only the host has<br>Digest with no decision model key<br>Gateway with no coding models key<br>Request of a digest push |
| 35 | Digest read before the push |
| 36 | Push of the found items only<br>Queued deletions with a digest |
| 37 | Digest read after the queue empties<br>Timed digest read |
| 38 | In sync with digests<br>Failure of a digest push |
| 39 | Pending restart with a digest<br>Configuration status read while pending |
| 40 | Unknown digest format |
| 41 | Deletions and the digest<br>Queue of deletions beside the digest<br>Item that the host lost |
| 42 | Capability of part C<br>Capability read before a fleet push<br>Fleet state for listed hosts alone<br>Host that refuses fleet state |
| 43 | Source of FleetStateDto<br>Revision of the fleet state<br>Revision written before the push<br>Name of the receiving host<br>Host entries of the fleet state<br>Held reason of a fleet host<br>Own entry of the source<br>Goal entries of the fleet state<br>Task entries of the fleet state<br>Truncated flag |
| 44 | Fields that the fleet state never has |
| 45 | Goals of the fleet state<br>Tasks of the fleet state<br>Ended goal in the fleet state |
| 46 | Goal limit of the fleet state<br>Task limit of the fleet state<br>Change that orders the fleet state<br>Sort of the fleet lists<br>Title length in the fleet state |
| 47 | Fleet push on ready and on change<br>No push for an unchanged content |
| 48 | One push for each settle |
| 49 | Retry of a failed fleet push<br>Newer content replaces a failed push<br>Failed fleet push beside other pushes<br>Sync state after a failed fleet push |
| 50 | Part C alone<br>Own client of the fleet pusher<br>Bus follow of the fleet pusher |
| 51 | One fleet state for each source<br>Older or equal revision<br>Answer to an older revision |
| 52 | File of the fleet states |
| 53 | Read of the fleet states<br>Fleet routes in OpenAPI |
| 54 | Read-only fleet state on the host<br>Only route that writes a fleet state<br>Fleet push with a session header |
| 55 | Event of a changed fleet state<br>Scope of fleet_updated<br>No fleet event on the link stream |
| 56 | Fleet state without parts A and B |
| 57 | Fields of ReceivedFleetStateDto<br>Time of received_at<br>received_at from the source<br>received_at of a repeated revision |
| Known gap | Ring in memory<br>Read after a host restart |
