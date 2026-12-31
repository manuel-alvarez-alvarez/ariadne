//! How long the daemon waits on an agent before it stops waiting.
//!
//! A daemon always runs on [`Timeouts::default`]. The values are given to
//! the runtime and the registry rather than written into them as constants
//! so that a test about one of them running out can shorten it, instead of
//! sitting out the real one.

use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// How long a stopping daemon lets its open requests finish once its
    /// listeners are closed and its event streams ended
    /// (install-service-and-release). A connection still open then is left
    /// behind.
    pub shutdown_drain: Duration,
    /// Fallback interval for repositories without a working webhook.
    pub forge_poll: Duration,
    /// How long one tunnel connection attempt may take (webhooks-and-tunnel).
    pub tunnel_connect: Duration,
    /// How long an up tunnel may hear nothing from the server, not even its
    /// ping, before it counts as down (webhooks-and-tunnel). smee.io pings
    /// every 30 seconds.
    pub tunnel_idle: Duration,
    /// The first wait before the tunnel reconnects. Each failed attempt
    /// doubles it, up to 60 seconds.
    pub tunnel_retry: Duration,
    /// The first wait before an `ssh://` host's forward is started again
    /// (hosts). Each exit doubles it, up to 60 seconds; a forward that came up
    /// resets it.
    pub ssh_retry: Duration,
    /// How long the call that asks an `ssh://` host without a `remote` for
    /// its user's `$HOME` may take before its forward starts (hosts).
    pub ssh_home: Duration,
    /// How long one probe of a forward's port may take: a request through
    /// the forward to the far daemon (hosts).
    pub ssh_probe: Duration,
    /// Bound each cleanup attempt for an SSH forward's process group.
    pub ssh_forward_end: Duration,
    /// Poll a terminated SSH group until every member has been reaped.
    pub ssh_forward_poll: Duration,
    /// Bound each SSH setup command, including release verification.
    pub worker_setup_command: Duration,
    /// Bound the clone a host runs for the sync of a repository it has no
    /// checkout of (hosts, "Clone request"). The sync waits this long and a
    /// minute more for the answer.
    pub repository_clone: Duration,
    /// How long the processes of a clone that ended, ran out or was cut off
    /// may take to end once killed (hosts, "End of the clone group").
    pub repository_clone_end: Duration,
    /// Bound the Rust installation and the release build of a source build
    /// on a worker (hosts, "Bound of a source build").
    pub worker_source_build: Duration,
    /// Bound each download and install of Node.js or uv into the worker
    /// user's home (hosts, "Bound of a runtime install").
    pub worker_runtime_install: Duration,
    /// The wait between two probes of a forward that has not answered yet
    /// (hosts).
    pub ssh_probe_interval: Duration,
    /// The wait between two health checks of a `ready` host, and of a
    /// `direct` host that is `down` (hosts).
    pub host_check: Duration,
    /// How long a `connecting` host may take to give its first good health
    /// answer before it is `down` (hosts).
    pub host_connect: Duration,
    /// How long a `ready` host may give no good health answer, since its
    /// last one, before it is `down` (hosts).
    pub host_unanswered: Duration,
    /// How long a host metric at `hold` must stay below its hold level
    /// before it leaves `hold` (hosts).
    pub host_hold_settle: Duration,
    /// How long the daemon waits after it starts an agent for a task or a
    /// request before it starts the next one
    /// (scheduler-attention-and-watchdogs, "Starts that are paced"). A newer
    /// load sample must be in too.
    pub agent_start_settle: Duration,
    /// The first wait before a failed push to a host is tried again (hosts).
    /// Each failure doubles it, up to 60 seconds; a push that succeeds
    /// resets it.
    pub host_sync_retry: Duration,
    /// The wait between two reads of the sync digest of a `ready` host
    /// (daemon-link, "Timed digest read").
    pub sync_digest_interval: Duration,
    /// The shortest wait between two fleet pushes to one host, and between
    /// two reads of what the fleet state holds (daemon-link, "One push for each
    /// settle").
    pub fleet_settle: Duration,
    /// The wait before the goal's daemon opens a lost event stream of a
    /// `ready` host again, or sends again a far task that the host did not
    /// answer (hosts).
    pub far_retry: Duration,
    /// How long one call of the goal's daemon to a host waits for the headers
    /// of its answer, for far tasks (hosts).
    pub far_call: Duration,
    /// Check whether worker maintenance has drained its admitted tasks.
    pub worker_maintenance: Duration,
    /// How long a burst of filesystem events on a repository's refs is held
    /// before a followed task branch is resolved. One commit writes the ref,
    /// its lock file and the reflog, and `git gc` rewrites `packed-refs`
    /// beside them; resolving on each would ask git the same question
    /// several times over.
    pub branch_debounce: Duration,
    /// How long one detail fetch of a pull request may take: its comments,
    /// checks and base, read off the forge after a repository fetch
    /// (pull-requests).
    pub forge_details: Duration,
    /// How long the reads of a pull request reuse one fetch of its base
    /// branch, a failed one too (pull-requests).
    pub base_fetch_reuse: Duration,
    /// How long a repository's poll worker pauses once a fetch answers that
    /// the forge's rate limit was hit, where the forge's own reset time
    /// could not be read (`ForgeClient::rate_limit_reset`).
    pub forge_rate_limit_pause: Duration,
    /// The longest wait between two timer fetches of a repository whose
    /// last fetch failed for a reason other than a rate limit. Each failure
    /// doubles the wait from `forge_poll`, up to this cap; the first fetch
    /// that works resets it.
    pub forge_poll_backoff_cap: Duration,
    /// How long a repository's poll worker waits after its first wake before
    /// it fetches: a further wake inside that fixed window folds into the
    /// same fetch, so a burst of webhook deliveries for one push costs one
    /// fetch rather than one per delivery.
    pub forge_wake_debounce: Duration,
    /// How long a killed agent's running turn has to end once it is
    /// cancelled.
    ///
    /// The prompt response a cancel draws is the only report of what that
    /// turn spent: an agent killed mid-turn — a relaunch that hands a column's
    /// agent its return, a cleanup whose `turn_end_grace` ran out — otherwise takes the turn's
    /// tokens with it. An adapter that honours `session/cancel` answers
    /// within a second; one that does not is killed when this runs out, as it
    /// was before.
    pub cancel_grace: Duration,
    /// How long the agent of a task that its own step call ended keeps its
    /// running turn before the daemon kills it.
    ///
    /// The `complete_step` or `fail_step` that ends a task is a tool call
    /// inside that turn: a kill at once reaches the agent before the call's
    /// result does. The agent is killed when the turn stops, or when this
    /// runs out, whichever comes first.
    pub turn_end_grace: Duration,
    /// How long a turn that ended waits for the agent to answer a message
    /// sent into it (acp-runtime, "Steering request with no answer"). An agent
    /// that never answers would otherwise hold every later prompt.
    pub steering_answer: Duration,
    /// How long the start of an explanation waits for its agent to take the
    /// picked model and effort (explanations). The start of an agent that needs
    /// longer is refused, so this leaves room for a slow first start. The
    /// source of a far task waits this long and `far_call` more.
    pub explainer_setup: Duration,
    /// How long one discovery ACP exchange and its OpenCode delete may each
    /// take.
    pub probe: Duration,
    /// How long a registry download may take, including its response body.
    pub registry_download: Duration,
    /// How long after a fetch of the model prices the daemon fetches them
    /// again (model-prices).
    pub price_interval: Duration,
    /// How often the daemon reads the clock to see if a price fetch is due.
    /// A sleep of the machine does not count on the timer, so one long wait
    /// would run late.
    pub price_check: Duration,
    /// How long a fetch of the model prices may take, including its body.
    pub price_download: Duration,
    /// How long the download of an agent archive may get no byte
    /// (agent-install, "Stalled download"). A dead connection must not hold the
    /// operation.
    pub agent_download_stall: Duration,
    /// How long npm or uv may take to install the package of an agent
    /// (agent-install, "Time limit of a runner").
    pub agent_package_install: Duration,
    /// How long the probe that ends an install or an upgrade may take
    /// (agent-install, "Probe at the end of an install"). The first start of a
    /// program can unpack files.
    pub agent_install_probe: Duration,
    /// The shortest wait between two events for the bytes of one download
    /// (agent-install, "Rate of download progress events").
    pub agent_download_progress: Duration,
    /// How long after a source read the digest of this daemon or sent it a
    /// set of agents the source still manages it (agent-install, "Managed
    /// host").
    pub agent_managed: Duration,
    /// How long one permission decision may take at the gateway model.
    pub ai_permissions_decision: Duration,
    /// How long an AI gateway may take to list its models (ai-gateways).
    pub ai_gateway_models: Duration,
    /// How long the ranking after a refresh waits for the models of the ready
    /// hosts (models-effort-and-pins).
    pub model_ranking_hosts: Duration,
    /// How long the default decision model may take to rank one model
    /// (models-effort-and-pins). No request waits for it, so a slow local model
    /// gets the time it needs.
    pub model_ranking_question: Duration,
    /// How long one advisory failure-diagnosis request may take at the
    /// gateway model (advisory-failure-diagnosis). The request is bounded by
    /// this alone: nothing an ACP driver or the scheduler waits for ever
    /// waits on it.
    pub failure_diagnosis_decision: Duration,
    /// How often a running turn's transcript is read again for what the
    /// launch has spent, so a long turn's figure moves before it ends.
    pub transcript_poll: Duration,
    /// The shortest gap between two stored events of one running tool call
    /// (acp-runtime, "One stored update for each interval"): its opening
    /// `pre_tool_use` or a stored `tool_call_update`. Every update still goes
    /// live to the console; this only keeps a call that reports many times a
    /// second from waking the scheduler and the activity feed for each report.
    pub tool_progress: Duration,
    /// How long one session's wakes are folded together before the scheduler
    /// reconciles the task behind them again (`crate::scheduler::coalesce`).
    ///
    /// The first wake of a burst is reconciled at once, so this is not a
    /// delay on anything the user waits for: it is the shortest gap between
    /// two reconciles of one session. Short enough that a turn which ends in
    /// the middle of a burst is acted on in a quarter of a second, long
    /// enough that an agent reporting a tool call every few milliseconds does
    /// not read the store out of connections.
    pub session_wake: Duration,
    /// How often the scheduler reconciles everything, whatever it has been
    /// woken about (`crate::scheduler`).
    ///
    /// Not how long a hand-off waits: everything a write can report — a task
    /// moving on, a plan approved, a verdict, an agent's own event — arrives
    /// as a `SchedEvent` and is acted on as it lands. What is left for the
    /// tick is the state nothing reports, and the one that costs an agent its
    /// turn is an agent that died before it could say so. This period is the
    /// ceiling on how long the successor of such an agent sits unstarted, so
    /// it is short — the pass costs a handful of indexed reads, which is
    /// cheap enough to make five seconds the wait rather than fifteen. A test
    /// about what a wake alone does lengthens it, so the tick cannot do the
    /// work the wake is being watched for.
    pub full_reconcile: Duration,
    /// How long the daemon waits before it sends "Every task is done" to an
    /// idle orchestrator again, at most three times, while the goal stays
    /// active (scheduler-attention-and-watchdogs, "Repeat of the done
    /// message"). One more interval after the third repeat, the goal gets a
    /// needs-attention item (needs-attention).
    pub goal_done_repeat: Duration,
    /// How often the write-ahead log is folded back into the database
    /// (`crate::checkpoint`). Nothing waits on it: it is the period of a
    /// clock, and a tick that finds readers in the way costs the next one
    /// nothing.
    pub checkpoint: Duration,
    /// How often the telemetry retention pass runs
    /// (`crate::telemetry::retention`): rolling up raw metric samples past
    /// an hour old, deleting what has aged past its own `telemetry_*_days`
    /// cutoff, then folding the telemetry file's write-ahead log back in.
    /// Nothing waits on it either, for the same reason as `checkpoint`.
    pub telemetry_retention: Duration,
    /// How long a test may wait for one dead agent launch to be noticed
    /// and retried (`crate::scheduler`'s spawn-retry budget). Not a pace
    /// the runtime itself keeps — a dead launch is noticed on the next
    /// [`Self::full_reconcile`] tick, whatever that is set to — but a real
    /// subprocess spawn and exit, proved under the full suite's own load
    /// on every core at once, taking longer than a short tick alone would
    /// suggest. A test driving that budget out sets this rather than
    /// keeping its own `Duration` constant, so every clock a test waits on
    /// stays in one place.
    pub dead_launch_patience: Duration,
    /// The wait before each of the three automatic retries of a task that
    /// failed for a rate limit or a quiet agent
    /// (scheduler-attention-and-watchdogs, "Times of the automatic retries").
    pub auto_retry_delays: [Duration; 3],
    /// How long a test may wait for one round trip through the telemetry
    /// pipeline: a captured log line reaching the store, or a log stream's
    /// next delta. Not a pace the runtime keeps either. Each SDK
    /// `force_flush` gives up after a fixed 5 seconds, and the batch it
    /// could not reach still clears the one export thread
    /// (`crate::telemetry`) on its own schedule. Under the full suite's load
    /// on every core at once, that took longer than the generic test wait.
    pub telemetry_pipeline_patience: Duration,
    /// How long a unit test may wait for another test process to build the
    /// shared template database (`crate::test_store`). Not a pace the
    /// runtime keeps. A wait that runs out opens a freshly migrated store
    /// instead, so the test still runs, only slower.
    pub template_store_patience: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            shutdown_drain: Duration::from_secs(10),
            cancel_grace: Duration::from_secs(5),
            turn_end_grace: Duration::from_secs(30),
            steering_answer: Duration::from_secs(5),
            explainer_setup: Duration::from_secs(60),
            probe: Duration::from_secs(5),
            registry_download: Duration::from_secs(30),
            price_interval: Duration::from_secs(24 * 60 * 60),
            price_check: Duration::from_secs(60 * 60),
            price_download: Duration::from_secs(60),
            agent_download_stall: Duration::from_secs(30),
            agent_package_install: Duration::from_secs(600),
            agent_install_probe: Duration::from_secs(60),
            agent_download_progress: Duration::from_secs(1),
            agent_managed: Duration::from_secs(300),
            ai_permissions_decision: Duration::from_secs(5),
            ai_gateway_models: Duration::from_secs(3),
            model_ranking_hosts: Duration::from_secs(10),
            model_ranking_question: Duration::from_secs(60),
            failure_diagnosis_decision: Duration::from_secs(5),
            transcript_poll: Duration::from_secs(15),
            tool_progress: Duration::from_secs(5),
            session_wake: Duration::from_millis(250),
            full_reconcile: Duration::from_secs(5),
            forge_poll: Duration::from_secs(300),
            tunnel_connect: Duration::from_secs(15),
            tunnel_idle: Duration::from_secs(90),
            tunnel_retry: Duration::from_secs(1),
            ssh_retry: Duration::from_secs(1),
            ssh_home: Duration::from_secs(15),
            ssh_probe: Duration::from_secs(5),
            ssh_forward_end: Duration::from_secs(5),
            ssh_forward_poll: Duration::from_millis(10),
            worker_setup_command: Duration::from_secs(120),
            repository_clone: Duration::from_secs(600),
            repository_clone_end: Duration::from_secs(5),
            worker_source_build: Duration::from_secs(3600),
            worker_runtime_install: Duration::from_secs(600),
            ssh_probe_interval: Duration::from_millis(200),
            host_check: Duration::from_secs(5),
            host_connect: Duration::from_secs(15),
            host_unanswered: Duration::from_secs(15),
            host_hold_settle: Duration::from_secs(60),
            agent_start_settle: Duration::from_secs(30),
            host_sync_retry: Duration::from_secs(1),
            sync_digest_interval: Duration::from_secs(60),
            fleet_settle: Duration::from_secs(1),
            far_retry: Duration::from_secs(1),
            far_call: Duration::from_secs(30),
            worker_maintenance: Duration::from_millis(100),
            branch_debounce: Duration::from_millis(50),
            forge_details: Duration::from_secs(30),
            base_fetch_reuse: Duration::from_secs(30),
            forge_rate_limit_pause: Duration::from_secs(900),
            forge_poll_backoff_cap: Duration::from_secs(3600),
            forge_wake_debounce: Duration::from_secs(5),
            goal_done_repeat: Duration::from_secs(600),
            checkpoint: Duration::from_secs(30),
            telemetry_retention: Duration::from_secs(3600),
            dead_launch_patience: Duration::from_secs(30),
            auto_retry_delays: [
                Duration::from_secs(15 * 60),
                Duration::from_secs(30 * 60),
                Duration::from_secs(60 * 60),
            ],
            telemetry_pipeline_patience: Duration::from_secs(120),
            template_store_patience: Duration::from_secs(30),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Timeouts;

    #[test]
    fn a_daemon_fetches_the_model_prices_once_a_day() {
        let day = Duration::from_secs(24 * 60 * 60);
        assert_eq!(Timeouts::default().price_interval, day);
    }

    #[test]
    fn a_daemon_retries_after_15_30_and_60_minutes() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        assert_eq!(
            Timeouts::default().auto_retry_delays,
            [minutes(15), minutes(30), minutes(60)]
        );
    }
}
