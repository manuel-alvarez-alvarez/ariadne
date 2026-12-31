# Rules of agent-relay

Each row maps a rule of `specs/038-agent-relay.md` to the requirements of
`openspec/specs/agent-relay/spec.md` that hold it. The main requirement of the
rule comes first. A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Relay command<br>Dispatch before daemon startup<br>Child process of the relay<br>Pipes of the child<br>Process group of the child<br>No shell for the arguments<br>Exit codes of the relay<br>Agent failure as an exit frame |
| 2 | Relay home<br>Relay session files<br>Session ID of a relay<br>Modes of the relay files<br>No overwrite of session files |
| 3 | Framing of the socket<br>Greeting of a connection<br>last_input_seq of the greeting<br>Version check of a client<br>Unsupported protocol version<br>Greeting outside the journal<br>Agent transport<br>Output frame of a line<br>Content of an output frame<br>Sequence of output frames<br>Order of output frames<br>Form of an output frame<br>Stderr frames |
| 4 | Journal before delivery<br>Format of the journal<br>Retention of frames<br>Collection without a daemon<br>Frames in memory |
| 5 | Replay request<br>Bound of the replay cursor<br>Start of delivery<br>Order of delivery<br>Cumulative acknowledgment<br>Backward acknowledgment<br>Durable acknowledgment<br>Disconnect before acknowledgment<br>Replacement of a connection<br>Malformed connection |
| 6 | Input numbers<br>Input to agent stdin<br>Replay before input<br>Line breaks in an input<br>Duplicate input<br>Queue capacity of an input<br>Journal of an input<br>Input records outside replay<br>Advance of last_input_seq<br>Full or closed stdin queue<br>Retry of a rejected input<br>Accepted input through a disconnect<br>Resend after a reconnect<br>Messages without ACP changes<br>Permission requests in the journal<br>Disconnection of a daemon |
| 7 | Detection of agent exit<br>Kill of the group after exit<br>Reap after the kill<br>No kill after the reap<br>Drain of the output pipes<br>Exit frame<br>Signal exit<br>Exited state<br>Acknowledgment of the exit frame<br>Files after the exit |
| 8 | Stop frame<br>Kill at a stop<br>Reap after a stop kill<br>Stop of a reaped agent<br>Files at a stop<br>Ctrl-C of the relay<br>Interrupt listener |
| 9 | Status line<br>Fields of the status line<br>States of the status line<br>Activity time<br>Status without a daemon<br>Status thread |
| 10 | Upgrade of the daemon executable<br>No restart for a new daemon<br>Older protocol versions<br>Protocol version 1<br>Semantics of version 1<br>Incompatible change |
