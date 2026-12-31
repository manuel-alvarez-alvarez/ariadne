# Rules of webhooks-and-tunnel

Each row maps a rule of `specs/027-webhooks-and-tunnel.md` to the requirements of
`openspec/specs/webhooks-and-tunnel/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| Scope | API on a port of its own<br>Same rows for both transports<br>News routing reads the rows |
| 1 | Listener of every daemon<br>Address of the listener<br>Bound address for the tunnel<br>Logged address of the listener<br>Address for a reverse proxy |
| 2 | Initial public URL<br>Handle of the public URL<br>Set and withdraw of the public URL<br>Reconciliation on a URL change |
| 3 | One route of the listener<br>Cap on a delivery body<br>Integration of a delivery<br>GitHub signature check<br>Refused credentials |
| 4 | Accepted delivery<br>Fetch of a delivery<br>Fetch instead of the payload<br>Burst of deliveries |
| 5 | Webhook fields of an integration<br>Defaults of the webhook fields<br>Secret of an integration<br>Secret stored before the hook<br>Secret kept private |
| 6 | Hook of an integration<br>Hook URL through the tunnel<br>Reconciliation of a hook<br>Events of a GitHub hook<br>Secret kept by a URL update<br>Hook body on standard input |
| 7 | Live hook<br>Fetch of a live hook<br>No duplicate registration fetch<br>Events that do not recreate the hook |
| 8 | Refused hook creation<br>Rights refusal<br>Invalid scope is no rights refusal<br>Flag of a rights refusal<br>Retry of a rights refusal<br>Successful retry<br>Retry with no URL<br>No retry of other refusals<br>Polling with no public URL<br>Withdrawal of the public URL<br>Hook ID kept through a withdrawal<br>Stored hook that is gone<br>Fetch after a lost hook<br>Failed hook state<br>Timer of a failed hook<br>Recovery of a failed hook |
| 9 | Disable deletes the hook<br>Disabled integration and deliveries<br>Replaced forge identity<br>Old hook removed with its own coordinates<br>Failed hook cleanup<br>Event of a hook status change |
| 10 | Webhook block of a forge DTO<br>Rights refused in the DTO<br>Fetch error of the DTO<br>Fetch error during a rate limit<br>Fetch error written by the worker<br>Webhook fields in repo inspect<br>Webhook pill of the repositories table<br>Icon and name of the webhook pill<br>Pill while the tunnel cannot be read<br>Pill with the tunnel on<br>Pill with the tunnel off<br>Disabled integration in the table<br>Pill with the webhook off<br>Pill of a rights refusal<br>Tooltip of a rights refusal<br>Switch and interval in the repository form |
| Behavior | Fetch mode of each hook state<br>No worker for a disabled integration |
| 22 | Switch and interval fields<br>Update of the switch and interval<br>Bounds of the interval<br>New forge identity keeps no switch or interval |
| 23 | Webhook switch off<br>Hook removed by the switch<br>Failed deletion by the switch<br>Switch on again |
| 24 | Timer wait of a repository<br>Backoff and pause from the wait<br>Live write of the switch and interval |
| 25 | Webhook flags of the repo commands<br>Switch and interval in repo inspect |
| 11 | Settings row of the tunnel<br>Tunnel off on a fresh installation<br>Writers of the tunnel switch<br>Upgrade of the tunnel subdomain<br>Tunnel keys of the config<br>Old subdomain key of the config |
| 12 | When the tunnel runs<br>Public URL without a tunnel |
| 13 | Listener on a smee.io channel<br>Channel of the tunnel<br>New random channel<br>Secrecy of a channel |
| 14 | Events of the channel stream<br>Post to the bound listener<br>No proxy on the loopback post<br>Route outside the webhooks<br>Headers passed on<br>Body passed unparsed<br>Signature through smee.io<br>Refusal of a lost delivery logged |
| 15 | One connection attempt<br>Time limit of a connection<br>Tunnel up<br>Hooks of an up tunnel |
| 16 | Tunnel down<br>Withdrawal by a down tunnel<br>Hooks of a down tunnel<br>Time of a down tunnel<br>One silence clock |
| 17 | Reconnect with backoff<br>Tunnel back up |
| 18 | Switch route of the tunnel<br>Switch off<br>Switch makes no forge change<br>Switch on<br>Switch off during a connection<br>Late success after a switch off<br>Switch survives a restart |
| 19 | Read of the tunnel<br>Off state of the tunnel<br>Event of the forge settings |
| 20 | Tunnel print command<br>Tunnel switch commands<br>Tunnel line of repo inspect<br>Tunnel in the settings dialog<br>Switch written when flipped |
| 26 | Tunnel switch pushed to hosts<br>Host channel of its own<br>Values that stay with the daemon |
| 21 | Shutdown of the tunnel and listener<br>Event streams at shutdown |
| The tunnel | Modes of each tunnel state |
