//! A scriptable stub ACP agent, as test support.
//!
//! [`stub_acp_agent`] links the compiled `acp-stub` binary that speaks ACP version 1 over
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
//! a Unix socket of the test's that a `session/new` connects to and waits
//! on until the test closes the connection (`new_wait_for`),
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
        let script = pnpm_launcher(
            "@agentclientprotocol+claude-agent-acp@0.79.0/node_modules/@agentclientprotocol/claude-agent-acp/bin/claude-agent-acp",
        );
        std::os::unix::fs::symlink(super::shared_script(&script), &link).unwrap();
        dir.as_os_str().to_os_string()
    }

    /// The same shim, except its text names a path under a package whose
    /// name only shares a prefix with the real one —
    /// `claude-agent-acp-legacy` — the way a substring check would wrongly
    /// accept but a path-component check does not.
    pub(crate) fn path_as_pnpm_shim_for_a_similarly_prefixed_package(
        &self,
        name: &str,
    ) -> OsString {
        let dir = Path::new(&self.bin).parent().unwrap();
        let link = dir.join(name);
        let _ = std::fs::remove_file(&link);
        let script = pnpm_launcher(
            "@agentclientprotocol+claude-agent-acp-legacy@0.1.0/node_modules/@agentclientprotocol/claude-agent-acp-legacy/bin/claude-agent-acp",
        );
        std::os::unix::fs::symlink(super::shared_script(&script), &link).unwrap();
        dir.as_os_str().to_os_string()
    }
}

/// A pnpm global shim script whose comment names `package_path` and whose
/// body execs the compiled `acp-stub` binary directly.
fn pnpm_launcher(package_path: &str) -> String {
    let stub_bin = env!("CARGO_BIN_EXE_acp-stub").replace('\'', "'\"'\"'");
    format!(
        "#!/bin/sh\n\
         # .pnpm/{package_path}\n\
         case \"$0\" in */*) dir=${{0%/*}} ;; *) resolved=$(command -v \"$0\"); dir=${{resolved%/*}} ;; esac\n\
         IFS= read -r parent < \"$dir/acp-parent-pid\"\n\
         exec '{stub_bin}' --script \"$parent\" \"$dir/acp-script.json\" \"$@\"\n"
    )
}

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

    // Link directly to the compiled `acp-stub` binary: one shared native
    // executable (so macOS never re-validates a fresh executable per test),
    // and no `/bin/sh` or `python3` startup overhead on every agent launch.
    let bin = dir.join("acp");
    let _ = std::fs::remove_file(&bin);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_acp-stub"), &bin).unwrap();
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
