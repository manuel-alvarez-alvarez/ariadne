//! A scriptable stub ACP agent, as test support.
//!
//! [`stub_acp_agent`] writes a python3 program that speaks ACP version 1 over
//! its standard input and output, answering from a script the test wrote:
//! the capabilities it declares, the configuration options it offers, the
//! ACP session modes it offers (`modes`, with `reject_mode` the one it
//! refuses), the
//! reply to each prompt — updates of any kind (message and thought chunks, a
//! plan, tool calls and as many updates of each as the test lists), a
//! permission request (`permission_by_prompt` picks it by a marker in the
//! prompt, so that one script serves sessions that run at once), a question (`elicitation`, an `elicitation/create`
//! the agent cancels at once with `withdraw_elicitation`), the stop reason, an exit mid-turn, a stdin closed
//! before the turn's answer (`close_stdin`), after which the agent reads
//! nothing more and stays up until it is killed, or a pause
//! (`wait_for`) a test holds the turn open on after its updates went out,
//! during which a `session/cancel` ends the turn as `cancelled`, with the
//! turn's usage, unless `ignore_cancel` says otherwise, and during which
//! `updates_when` sends more updates once a file exists, `updates_on_trigger`
//! sends its next update each time its file appears and removes the file,
//! `new_updates` sends
//! after `session/new`, and `between_turn_updates` sends once a test creates
//! its marker file — an update that names `as_session` goes out under that
//! session id, a subagent's, `updates_first` goes out before the turn's
//! permission request, and `permission_session` names the session that asks — and the stored sessions a load or resume finds, which
//! the script names, a file a load or resume waits on (`load_wait_for`),
//! and how long the agent
//! takes to come up at all (`start_delay`, in seconds). With `writer_child`
//! it is codex-acp's shape: the conversation is written by a child process
//! the agent starts, which outlives the agent by [`WRITER_LINGER_SECS`]
//! unless it is killed too, and a stored session resumed while another
//! agent's child still writes it is refused as having an active writer. The
//! harness registers it as the registry agent `stub` ([`registry_home`] for
//! a script of the test's own), the daemon spawns it as the agent, and the
//! test reads everything the daemon sent back out of its log — each message
//! tagged with the Ariadne session the agent process ran under.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// How long a `writer_child` agent's writer lives on once the agent is gone,
/// the way `codex app-server` finishes up after its client closes: longer
/// than any wait a test gives a kill.
pub(crate) const WRITER_LINGER_SECS: u64 = 30;

/// One stub agent on disk: the executable the registry runs, and the files it
/// reports through.
pub(crate) struct StubAcpAgent {
    /// The wrapper script the daemon spawns.
    pub bin: String,
    script_file: PathBuf,
    log: PathBuf,
    launches: PathBuf,
    pid_file: PathBuf,
}

impl StubAcpAgent {
    pub(crate) fn set_parent_pid(&self, pid: u32) {
        let dir = Path::new(&self.bin).parent().unwrap();
        std::fs::write(dir.join("acp-parent-pid"), pid.to_string()).unwrap();
    }
    /// Every JSON-RPC message the daemon sent, in the order it arrived.
    ///
    /// The stub's own `log()` can still be mid-write on a long message: its
    /// `open`-`write`-`close` is one `write(2)` only while the text fits the
    /// buffer, so a read racing a longer one can see a prefix with no
    /// trailing newline yet. That prefix is dropped rather than parsed, same
    /// as everything after the last complete line — it belongs to the next
    /// read, once the writer finishes it.
    pub(crate) fn messages(&self) -> Vec<Value> {
        let content = std::fs::read_to_string(&self.log).unwrap_or_default();
        let complete = match content.rfind('\n') {
            Some(end) => &content[..end],
            None => "",
        };
        complete
            .lines()
            .map(|line| serde_json::from_str(line).expect("a logged JSON-RPC message"))
            .collect()
    }

    /// The methods of the requests among them.
    pub(crate) fn methods(&self) -> Vec<String> {
        self.messages()
            .iter()
            .filter_map(|m| m.get("method").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }

    /// The params of every request of `method`.
    pub(crate) fn calls_of(&self, method: &str) -> Vec<Value> {
        self.messages()
            .into_iter()
            .filter(|m| m.get("method").and_then(Value::as_str) == Some(method))
            .map(|m| m.get("params").cloned().unwrap_or_default())
            .collect()
    }

    /// The text of every `session/prompt` the agent processes of one Ariadne
    /// session were sent, in order.
    pub(crate) fn prompts_for(&self, session_id: &str) -> Vec<String> {
        self.messages()
            .into_iter()
            .filter(|m| m.get("method").and_then(Value::as_str) == Some("session/prompt"))
            .filter(|m| m.get("ariadne_session").and_then(Value::as_str) == Some(session_id))
            .filter_map(|m| {
                m.pointer("/params/prompt/0/text")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect()
    }

    /// The arguments every agent process of one Ariadne session was started
    /// with behind the stub's own command, one list per process, in order.
    pub(crate) fn launches_for(&self, session_id: &str) -> Vec<Vec<String>> {
        std::fs::read_to_string(&self.launches)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).expect("a logged launch"))
            .filter(|launch| {
                launch.get("ariadne_session").and_then(Value::as_str) == Some(session_id)
            })
            .map(|launch| {
                launch["argv"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .collect()
    }

    /// The codex-acp initial mode each process of one Ariadne session received.
    pub(crate) fn codex_modes_for(&self, session_id: &str) -> Vec<Option<String>> {
        std::fs::read_to_string(&self.launches)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).expect("a logged launch"))
            .filter(|launch| {
                launch.get("ariadne_session").and_then(Value::as_str) == Some(session_id)
            })
            .map(|launch| {
                launch
                    .get("codex_mode")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect()
    }

    /// The `CODEX_CONFIG` each launch of `session_id` ran under, parsed.
    pub(crate) fn codex_configs_for(&self, session_id: &str) -> Vec<Option<Value>> {
        std::fs::read_to_string(&self.launches)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).expect("a logged launch"))
            .filter(|launch| {
                launch.get("ariadne_session").and_then(Value::as_str) == Some(session_id)
            })
            .map(|launch| {
                launch
                    .get("codex_config")
                    .and_then(Value::as_str)
                    .map(|config| serde_json::from_str(config).expect("CODEX_CONFIG is JSON"))
            })
            .collect()
    }

    /// Forget every message logged so far: what a test starts asserting from
    /// after the discovery probe has already driven the stub once.
    pub(crate) fn clear_messages(&self) {
        let _ = std::fs::remove_file(&self.log);
    }

    /// Change what the stub answers from now on. Each agent process reads
    /// the script as it starts, so the next one the daemon spawns follows
    /// this one: how a test moves the world under a daemon between two
    /// requests.
    pub(crate) fn reprogram(&self, script: Value) {
        write_script_file(
            &self.script_file,
            script,
            &self.log,
            &self.launches,
            &self.pid_file,
        );
    }

    /// The pid of the child a `writer_child` agent process started, once it
    /// has written it down — the last process's, like [`Self::pid`].
    pub(crate) fn writer_pid(&self) -> Option<u32> {
        std::fs::read_to_string(format!("{}.writer", self.pid_file.display()))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// The agent process's pid, once it has written it down.
    pub(crate) fn pid(&self) -> Option<u32> {
        std::fs::read_to_string(&self.pid_file)
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Whether that process still exists — a reaped child does not, where an
    /// unreaped zombie still would.
    pub(crate) fn process_is_alive(&self) -> bool {
        self.pid().is_some_and(pid_is_alive)
    }

    /// A `PATH` holding this stub under each of `names`: the machine the
    /// registry searches, with those agents installed on it.
    ///
    /// Every name is a link to the one launcher the stubs share, so no new
    /// executable is created — macOS checks each of those alone, and the
    /// tests then wait for each other.
    pub(crate) fn path_with(&self, names: &[&str]) -> OsString {
        let dir = Path::new(&self.bin).parent().unwrap();
        for name in names {
            let link = dir.join(name);
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&self.bin, &link).unwrap();
        }
        dir.as_os_str().to_os_string()
    }

    /// The same `PATH`, holding this stub under each `(package, name)` the
    /// way a package manager leaves it: the file under the directories of
    /// the package, and the command a link to it. That is what a name only
    /// a package gives has to look like to be discovered under it.
    pub(crate) fn path_with_packaged(&self, installed: &[(&str, &str)]) -> OsString {
        let dir = Path::new(&self.bin).parent().unwrap();
        for (package, name) in installed {
            install_package(dir, package, name, Path::new(&self.bin));
        }
        dir.as_os_str().to_os_string()
    }

    /// A `PATH` holding this stub under `name` as a pnpm global shim: a
    /// script, not a symlink, whose own text names the path pnpm resolves it
    /// through — [`PNPM_LAUNCHER`] names `@agentclientprotocol/claude-agent-acp`
    /// — so the symlink chain never reaches the package, and only the
    /// shim's text does.
    pub(crate) fn path_as_pnpm_shim(&self, name: &str) -> OsString {
        let dir = Path::new(&self.bin).parent().unwrap();
        let link = dir.join(name);
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(super::shared_script(PNPM_LAUNCHER), &link).unwrap();
        dir.as_os_str().to_os_string()
    }

    /// The same shim, except its text names a path under a package whose
    /// name only shares a prefix with the real one —
    /// [`PNPM_LAUNCHER_LEGACY_PREFIX`] names
    /// `@agentclientprotocol/claude-agent-acp-legacy` — the way a substring
    /// check would wrongly accept but a path-component check does not.
    pub(crate) fn path_as_pnpm_shim_for_a_similarly_prefixed_package(
        &self,
        name: &str,
    ) -> OsString {
        let dir = Path::new(&self.bin).parent().unwrap();
        let link = dir.join(name);
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(super::shared_script(PNPM_LAUNCHER_LEGACY_PREFIX), &link)
            .unwrap();
        dir.as_os_str().to_os_string()
    }
}

/// Like [`LAUNCHER`], behind a name a pnpm global shim carries: a real pnpm
/// shim is a script rather than a symlink, and its own text names the path
/// pnpm resolves it through — here, a comment naming
/// `@agentclientprotocol/claude-agent-acp`, the way the real path would.
const PNPM_LAUNCHER: &str = "#!/bin/sh\n\
# .pnpm/@agentclientprotocol+claude-agent-acp@0.79.0/node_modules/@agentclientprotocol/claude-agent-acp/bin/claude-agent-acp\n\
case \"$0\" in */*) dir=${0%/*} ;; *) resolved=$(command -v \"$0\"); dir=${resolved%/*} ;; esac\n\
IFS= read -r parent < \"$dir/acp-parent-pid\"\n\
exec python3 -S \"$dir/acp-stub.py\" \"$parent\" \"$dir/acp-script.json\" \"$@\"\n";

/// Like [`PNPM_LAUNCHER`], except the path in its comment names
/// `claude-agent-acp-legacy`, a package of its own that merely shares the
/// real one's name as a prefix: a path a substring check would mistake for
/// the real package, and a path-component check would not.
const PNPM_LAUNCHER_LEGACY_PREFIX: &str = "#!/bin/sh\n\
# .pnpm/@agentclientprotocol+claude-agent-acp-legacy@0.1.0/node_modules/@agentclientprotocol/claude-agent-acp-legacy/bin/claude-agent-acp\n\
case \"$0\" in */*) dir=${0%/*} ;; *) resolved=$(command -v \"$0\"); dir=${resolved%/*} ;; esac\n\
IFS= read -r parent < \"$dir/acp-parent-pid\"\n\
exec python3 -S \"$dir/acp-stub.py\" \"$parent\" \"$dir/acp-script.json\" \"$@\"\n";

/// Install `name` on `dir` as a package manager does: `program` under the
/// directories `package` is unpacked into, and `name` itself a link to it.
/// The program is the caller's — this stub, or anything else a test wants
/// found under that name.
pub(crate) fn install_package(dir: &Path, package: &str, name: &str, program: &Path) {
    let home = dir.join("packages").join(package).join("bin");
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join(name);
    let link = dir.join(name);
    for path in [&file, &link] {
        let _ = std::fs::remove_file(path);
    }
    std::os::unix::fs::symlink(program, &file).unwrap();
    std::os::unix::fs::symlink(&file, &link).unwrap();
}

/// Whether `pid` still exists. A relaunch starts a second agent process that
/// overwrites the pid file, so a test that watches the first one dies keeps
/// its pid and asks here.
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .is_ok_and(|status| status.success())
}

/// A home whose `config.toml` registers the stub as the agent `stub`, for a
/// harness built over it with [`super::HarnessBuilder::home`].
pub(crate) fn registry_home(stub: &StubAcpAgent) -> PathBuf {
    registry_home_as(stub, "stub")
}

/// The same, with the stub registered under `agent_id`.
pub(crate) fn registry_home_as(stub: &StubAcpAgent, agent_id: &str) -> PathBuf {
    let home = Path::new(&stub.bin).parent().unwrap().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = {agent_id:?}\ncommand = [{:?}]\n",
            stub.bin
        ),
    )
    .unwrap();
    home
}

/// Wait for discovery to accept the stub, then drop the probes' traffic
/// from its log, so a test reads only what the daemon sent its agents.
///
/// A probe under full-suite load can run out its timeout: probe again until
/// the stub is accepted, so no test reads a timed-out snapshot.
pub(crate) async fn discovery_settled(h: &super::Harness, stub: &StubAcpAgent) {
    discovery_accepted(h, stub, "stub").await;
}

/// The same, for a stub registered under `agent_id`.
pub(crate) async fn discovery_accepted(h: &super::Harness, stub: &StubAcpAgent, agent_id: &str) {
    let accepted = || async {
        h.launcher.registry.agents().await.iter().any(|agent| {
            agent.id == agent_id && agent.status == ariadne_api::agents::AcpAgentStatus::Ready
        })
    };
    super::eventually(super::TIMEOUT, "discovery to accept the stub", || async {
        if accepted().await {
            return true;
        }
        h.launcher.registry.refresh().await;
        accepted().await
    })
    .await;
    stub.clear_messages();
}

/// One configuration option in the ACP shape, as the stub offers it.
pub(crate) fn option(id: &str, category: &str, current: &str) -> Value {
    json!({
        "id": id,
        "name": id,
        "category": category,
        "type": "select",
        "currentValue": current,
        "options": [],
    })
}

/// The script most tests want: version 1, a resumable agent, a model and a
/// thought-level option, and one prompt turn that runs a tool call and
/// answers "done".
pub(crate) fn script() -> Value {
    json!({
        "capabilities": {"loadSession": true, "sessionCapabilities": {"resume": {}}},
        "session_id": "stub-session",
        "config_options": [
            option("model-id", "model", "old-model"),
            option("effort-id", "thought_level", "low"),
        ],
        "prompts": [{
            "updates": [
                {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Read",
                 "rawInput": {"path": "README.md"}},
                {"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "title": "Read",
                 "status": "completed"},
                {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "done"}},
            ],
            "stop_reason": "end_turn",
        }],
    })
}

/// Write the stub into `dir` and answer with the handle the test drives it
/// by. The script is `script()` with whatever the test changed.
pub(crate) fn stub_acp_agent(dir: &Path, script: Value) -> StubAcpAgent {
    let log = dir.join("acp-messages.jsonl");
    let launches = dir.join("acp-launches.jsonl");
    let pid_file = dir.join("acp-agent.pid");
    let script_file = dir.join("acp-script.json");
    write_script_file(&script_file, script, &log, &launches, &pid_file);
    std::fs::write(dir.join("acp-parent-pid"), std::process::id().to_string()).unwrap();

    std::fs::write(dir.join("acp-stub.py"), STUB).unwrap();
    // The launcher is one shared file (see `shared_script`), linked into
    // `dir`. It finds the stub and the script of this test next to the link
    // it was started by. A second stub in the same `dir` replaces the link.
    let bin = dir.join("acp");
    let _ = std::fs::remove_file(&bin);
    std::os::unix::fs::symlink(super::shared_script(LAUNCHER), &bin).unwrap();
    StubAcpAgent {
        bin: bin.display().to_string(),
        script_file,
        log,
        launches,
        pid_file,
    }
}

/// The script as the stub reads it: the test's, plus where to report.
fn write_script_file(
    script_file: &Path,
    mut script: Value,
    log: &Path,
    launches: &Path,
    pid_file: &Path,
) {
    script["log"] = json!(log.display().to_string());
    script["launches"] = json!(launches.display().to_string());
    script["pid_file"] = json!(pid_file.display().to_string());
    script["writer_linger_secs"] = json!(WRITER_LINGER_SECS);
    std::fs::write(script_file, serde_json::to_string_pretty(&script).unwrap()).unwrap();
}

/// What the registry launches: the stub and the script next to the link
/// the launcher was started by. `$0` is that link, not the shared file.
const LAUNCHER: &str = "#!/bin/sh\n\
case \"$0\" in */*) dir=${0%/*} ;; *) resolved=$(command -v \"$0\"); dir=${resolved%/*} ;; esac\n\
IFS= read -r parent < \"$dir/acp-parent-pid\"\n\
exec python3 -S \"$dir/acp-stub.py\" \"$parent\" \"$dir/acp-script.json\" \"$@\"\n";

/// The stub itself: single-threaded, line-oriented, and honest about order —
/// it answers exactly what the script says, logs every incoming message, and
/// exits on stdin closing, the way an ACP agent ends with its client.
const STUB: &str = r#"#!/usr/bin/env python3
import json, os, select, subprocess, sys, threading, time

parent = int(sys.argv[1])
script = json.load(open(sys.argv[2]))
def parent_alive():
    # kill(pid, 0) still succeeds for an unreaped zombie. A direct child is
    # reparented as soon as its parent dies, so getppid detects that state
    # without requiring anyone else to reap the former parent first.
    if os.getppid() != parent and not script.get("relay_parent", False):
        return False
    try:
        os.kill(parent, 0)
    except OSError:
        return False
    return True
def orphaned():
    # Ends with the test process, however that one ends.
    while parent_alive():
        time.sleep(0.2)
    os._exit(0)
threading.Thread(target=orphaned, daemon=True).start()

if not parent_alive():
    os._exit(0)
if sys.argv[3:5] == ["session", "delete"]:
    with open(script["log"], "a") as f:
        f.write(json.dumps({"method": "cli/session/delete", "args": sys.argv[3:]}) + "\n")
    sys.exit(script.get("delete_exit", 0))
# An agent slow to come up: nothing is said, and nothing read, until
# `start_delay` seconds have passed — the window in which the daemon has
# launched a session and heard nothing from it yet.
time.sleep(float(script.get("start_delay", 0)))
# Unbuffered, so a poll on the descriptor is the truth about what is left to
# read: a buffered reader could hold a line the poll can no longer see.
stdin = os.fdopen(0, "rb", buffering=0)
with open(script["pid_file"], "w") as f:
    f.write(str(os.getpid()))
with open(script["launches"], "a") as f:
    f.write(json.dumps({"ariadne_session": os.environ.get("ARIADNE_SESSION_ID"),
                        "codex_mode": os.environ.get("INITIAL_AGENT_MODE"),
                        "codex_config": os.environ.get("CODEX_CONFIG"),
                        "argv": sys.argv[3:]}) + "\n")

# The process that writes the conversation, as codex-acp's `codex
# app-server` does: a child of the agent that ends once the agent is gone —
# its stdin closes — but only after a while, unless it is killed with the
# agent's process group. Only an agent launched for a session starts one, so
# a discovery probe leaves nothing behind.
writer = None
if script.get("writer_child") and os.environ.get("ARIADNE_SESSION_ID"):
    writer = subprocess.Popen(
        [sys.executable, "-c",
         "import sys, time; sys.stdin.buffer.read(); time.sleep(%d)"
         % script["writer_linger_secs"]],
        stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with open(script["pid_file"] + ".writer", "w") as f:
        f.write(str(writer.pid))


def alive(pid):
    """Whether `pid` runs: a zombie has let go of everything it held."""
    state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)],
                           capture_output=True, text=True).stdout.strip()
    return bool(state) and not state.startswith("Z")


def claim_writer(session, resumed):
    """Make this agent's child the conversation's writer — refused, for a
    resume, while another agent's child still is."""
    if writer is None:
        return
    lock = os.path.join(os.path.dirname(script["pid_file"]), "writer-%s" % session)
    try:
        holder = int(open(lock).read())
    except (OSError, ValueError):
        holder = None
    if resumed and holder is not None and holder != writer.pid and alive(holder):
        raise Failure(-32603, "thread %s already has an active writer" % session)
    with open(lock, "w") as f:
        f.write(str(writer.pid))


options = script.get("config_options", [])
prompts = list(script.get("prompts", []))
permissions = 0
elicitations = 0


class Failure(Exception):
    def __init__(self, code, message, data=None):
        self.code, self.message, self.data = code, message, data


def log(message):
    message = dict(message)
    message["ariadne_session"] = os.environ.get("ARIADNE_SESSION_ID")
    with open(script["log"], "a") as f:
        f.write(json.dumps(message) + "\n")


def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def read():
    # A stdin the turn closed reads nothing more: the agent stays up, its
    # stdout open, until it is killed.
    while stdin.closed:
        time.sleep(0.05)
    line = stdin.readline()
    if not line:
        sys.exit(0)
    message = json.loads(line)
    log(message)
    return message


def cancelled_meanwhile():
    """Whether a `session/cancel` arrived on stdin — read without blocking,
    so a paused turn can keep waiting on its file. Anything else that
    arrives is logged and dropped, as an agent mid-turn would ignore it."""
    while select.select([stdin], [], [], 0)[0]:
        if read().get("method") == "session/cancel":
            return True
    return False


def send_updates(session, updates):
    # An update that names `as_session` goes out under that session id: a
    # child session an agent announced, as codex-acp and claude-agent-acp
    # send their subagents' updates.
    for update in updates:
        update = dict(update)
        under = update.pop("as_session", session)
        send({"jsonrpc": "2.0", "method": "session/update",
              "params": {"sessionId": under, "update": update}})


def send_between_turn_updates():
    between = script.get("between_turn_updates")
    if not between:
        return
    marker = between.get("wait_for")
    # Stand-in poll: hold the updates until the test creates the marker.
    while marker and not os.path.exists(marker):
        time.sleep(0.01)
    send_updates(script.get("session_id", "stub-session"), between.get("updates", []))
    script.pop("between_turn_updates", None)


def respond(request):
    global permissions, elicitations
    method = request.get("method")
    if method in script.get("unsupported_methods", []):
        raise Failure(-32601, "method not supported: %s" % method)
    sid = script.get("session_id", "stub-session")
    if method == "initialize":
        initialized = {"protocolVersion": script.get("protocol_version", 1),
                       "agentCapabilities": script.get("capabilities", {})}
        if "agent_info" in script:
            initialized["agentInfo"] = script["agent_info"]
        return initialized
    if method == "session/new":
        claim_writer(sid, resumed=False)
        opened = {"sessionId": sid, "configOptions": options}
        if "modes" in script:
            opened["modes"] = script["modes"]
        return opened
    if method in ("session/load", "session/resume"):
        wanted = request.get("params", {}).get("sessionId")
        if wanted in script.get("stored_sessions", []):
            claim_writer(wanted, resumed=True)
            send_updates(wanted, script.get("load_updates", []))
            # Stand-in poll: hold the reopen until the test creates the file.
            held = script.get("load_wait_for")
            if held:
                open(held + ".reached", "w").close()
                while not os.path.exists(held):
                    time.sleep(0.01)
            reopened = {"configOptions": options}
            if "modes" in script:
                reopened["modes"] = script["modes"]
            return reopened
        raise Failure(-32001, "unknown session %s" % wanted)
    if method == "session/close":
        return {}
    if method == "session/set_config_option":
        params = request["params"]
        if params.get("value") == script.get("reject_config_value"):
            raise Failure(-32000, "the agent refused the option")
        # An agent that settles a value on another id of its own.
        settled = script.get("settle_config_values", {}).get(params.get("value"), params.get("value"))
        for option in options:
            if option.get("id") == params.get("configId"):
                option["currentValue"] = settled
        return {"configOptions": options}
    if method == "session/set_mode":
        mode = request["params"].get("modeId")
        if "modes" not in script or mode == script.get("reject_mode"):
            raise Failure(-32000, "the agent refused the mode")
        script["modes"]["currentModeId"] = mode
        return {}
    if method == "session/prompt":
        turn = prompts.pop(0) if prompts else {}
        if "error" in turn:
            error = turn["error"]
            raise Failure(error["code"], error["message"], error.get("data"))
        # What the turn says before its permission request: a subagent
        # announced before the child asks.
        send_updates(sid, turn.get("updates_first", []))
        # One script for many sessions at once: the first entry whose
        # marker is in the prompt gives the turn its permission request.
        for marker, permission in turn.get("permission_by_prompt", []):
            if marker in json.dumps(request["params"].get("prompt")):
                turn = dict(turn, permission=permission)
                break
        if "permission" in turn:
            permissions += 1
            request_permission = dict(turn["permission"])
            request_permission["sessionId"] = turn.get("permission_session", sid)
            send({"jsonrpc": "2.0", "id": "permission-%d" % permissions,
                  "method": "session/request_permission",
                  "params": request_permission})
            read()  # the client's answer, logged like everything else
        stop_reason = turn.get("stop_reason", "end_turn")
        if "elicitation" in turn:
            # A question with the agent's own tool: an `elicitation/create`
            # held until the client answers it. The answer goes back as the
            # turn's text, the way a model reads it. `withdraw_elicitation`
            # has the agent cancel its own request at once.
            elicitations += 1
            asked = dict(turn["elicitation"])
            asked.setdefault("mode", "form")
            asked["sessionId"] = sid
            eid = "elicitation-%d" % elicitations
            send({"jsonrpc": "2.0", "id": eid, "method": "elicitation/create",
                  "params": asked})
            if turn.get("withdraw_elicitation"):
                send({"jsonrpc": "2.0", "method": "$/cancel_request",
                      "params": {"requestId": eid}})
            while True:
                reply = read()
                if reply.get("id") == eid and "method" not in reply:
                    break
                if reply.get("method") == "session/cancel":
                    stop_reason = "cancelled"
            send_updates(sid, [{"sessionUpdate": "agent_message_chunk",
                                "content": {"type": "text", "text": "answer: " + json.dumps(
                                    reply.get("result"), sort_keys=True)}}])
        send_updates(sid, turn.get("updates", []))
        wait_for = turn.get("wait_for")
        if wait_for:
            # Everything the turn has to say is out; now sit on it until the
            # test lets go — the window a "while a turn runs" test needs —
            # or until the client cancels the turn, unless the script has
            # this agent ignore the cancel.
            with open(wait_for + ".reached", "w") as f:
                f.write("1")
            # What the held turn still has to say, once the test says so:
            # `updates_when` names a file and the updates to send once it
            # exists, the way an agent reports a tool call ending mid-turn.
            late = turn.get("updates_when")
            # `updates_on_trigger`: one update each time the test creates
            # the file, which the stub removes as it sends.
            trigger = turn.get("updates_on_trigger")
            while not os.path.exists(wait_for):
                if late and os.path.exists(late["file"]):
                    send_updates(sid, late.get("updates", []))
                    late = None
                if trigger and trigger["updates"] and os.path.exists(trigger["file"]):
                    os.remove(trigger["file"])
                    send_updates(sid, [trigger["updates"].pop(0)])
                if cancelled_meanwhile() and not turn.get("ignore_cancel"):
                    stop_reason = "cancelled"
                    break
                # Stand-in poll: the pace of the turn's cancel and late-update checks.
                time.sleep(0.01)
        if "exit" in turn:
            sys.exit(int(turn["exit"]))
        if turn.get("close_stdin"):
            # Closed before the answer goes out, so the next request the
            # client writes finds no reader.
            stdin.close()
        # A cancelled turn reports what it spent too, as ACP has it.
        response = {"stopReason": stop_reason}
        if "meta" in turn:
            response["_meta"] = turn["meta"]
        if "usage" in turn:
            response["usage"] = turn["usage"]
        if "quota" in turn:
            response["_meta"] = {"quota": {"token_count": turn["quota"]}}
        return response
    raise Failure(-32601, "method not supported: %s" % method)


while True:
    message = read()
    if "method" not in message or "id" not in message:
        continue  # a response to our own request, or a notification
    if message["method"] in script.get("silent_methods", []):
        continue  # an agent that stops answering, for the client's timeout
    try:
        send({"jsonrpc": "2.0", "id": message["id"], "result": respond(message)})
        if message["method"] == "session/new":
            send_updates(script.get("session_id", "stub-session"), script.get("new_updates", []))
        if message["method"] == "session/prompt":
            send_between_turn_updates()
    except Failure as failure:
        error = {"code": failure.code, "message": failure.message}
        if failure.data is not None:
            error["data"] = failure.data
        send({"jsonrpc": "2.0", "id": message["id"], "error": error})
"#;

#[cfg(test)]
mod message_log_tests {
    use super::StubAcpAgent;
    use std::io::Write;

    fn agent_over(log: std::path::PathBuf) -> StubAcpAgent {
        StubAcpAgent {
            bin: String::new(),
            script_file: log.with_file_name("script.json"),
            launches: log.with_file_name("launches.jsonl"),
            pid_file: log.with_file_name("pid"),
            log,
        }
    }

    /// `log()` in the stub's own Python (`STUB`) opens the file, writes one
    /// `json.dumps(message) + "\n"` and closes it, which stays one atomic
    /// `write(2)` only while the text fits the buffer `TextIOWrapper` holds
    /// before it flushes in pieces — a prompt long enough to spill past it
    /// leaves a reader able to see a prefix with no trailing newline yet, the
    /// shape that produced a real `EOF while parsing a string` panic in CI
    /// (`prompts::a_return_and_a_nudge_assemble_word_for_word`). A line still
    /// missing its newline is still being written, so a read must leave it
    /// for the next poll rather than parse it as one more message.
    #[test]
    fn a_line_still_missing_its_newline_is_left_for_the_next_read() {
        let dir = tempfile::tempdir().unwrap();
        let agent = agent_over(dir.path().join("log.jsonl"));
        let mut file = std::fs::File::create(&agent.log).unwrap();
        file.write_all(
            concat!(
                r#"{"method":"session/prompt"}"#,
                "\n",
                r#"{"method":"session/update","par"#,
            )
            .as_bytes(),
        )
        .unwrap();
        drop(file);

        assert_eq!(
            agent.messages(),
            vec![serde_json::json!({"method": "session/prompt"})]
        );
    }

    #[test]
    fn every_complete_line_is_read_even_with_none_torn() {
        let dir = tempfile::tempdir().unwrap();
        let agent = agent_over(dir.path().join("log.jsonl"));
        std::fs::write(&agent.log, "{\"a\":1}\n{\"a\":2}\n").unwrap();

        assert_eq!(
            agent.messages(),
            vec![serde_json::json!({"a": 1}), serde_json::json!({"a": 2})]
        );
    }
}
