//! Compiled scriptable ACP stub agent for `ariadne-daemon` integration tests.
//!
//! Replaces the per-spawn `python3 -S acp-stub.py` interpreter with a native
//! binary that speaks ACP JSON-RPC 2.0 over stdin/stdout, preserving every
//! script option and process-lifetime guarantee of `tests/it/common/acp.rs`.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use serde_json::{Map, Value, json};

struct Failure {
    code: i64,
    message: String,
    data: Option<Value>,
}

struct StubState {
    script: Value,
    log_path: PathBuf,
    pid_file: PathBuf,
    options: Vec<Value>,
    prompts: VecDeque<Value>,
    steers: VecDeque<Value>,
    /// Steering answers held back, each with its `answer_at`.
    late_answers: Vec<(String, Value)>,
    permissions: usize,
    elicitations: usize,
    writer: Option<WriterChild>,
    stdin_buf: Vec<u8>,
    stdin_closed: bool,
    authenticated: bool,
}

struct WriterChild {
    pid: u32,
    _child: Child,
    _stdin: Option<ChildStdin>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--writer-linger") {
        let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
        let mut sink = Vec::new();
        let _ = io::stdin().read_to_end(&mut sink);
        std::thread::sleep(Duration::from_secs(secs));
        return;
    }

    let (parent, script_path, agent_args) = parse_invocation(&args);
    let script_text = std::fs::read_to_string(&script_path).expect("read acp script");
    let script: Value = serde_json::from_str(&script_text).expect("parse acp script");
    let relay_parent = script
        .get("relay_parent")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if !parent_alive(parent, relay_parent) {
        std::process::exit(0);
    }
    std::thread::spawn(move || {
        while parent_alive(parent, relay_parent) {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::process::exit(0);
    });

    let log_path = PathBuf::from(script["log"].as_str().expect("script.log"));
    let launches_path = PathBuf::from(script["launches"].as_str().expect("script.launches"));
    let pid_file = PathBuf::from(script["pid_file"].as_str().expect("script.pid_file"));

    if agent_args.len() >= 2 && agent_args[0] == "session" && agent_args[1] == "delete" {
        append_json_line(
            &log_path,
            &json!({"method": "cli/session/delete", "args": agent_args}),
        );
        let code = script
            .get("delete_exit")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32;
        std::process::exit(code);
    }

    let start_delay = script
        .get("start_delay")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if start_delay > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(start_delay));
    }

    std::fs::write(&pid_file, std::process::id().to_string()).expect("write pid file");
    append_json_line(
        &launches_path,
        &json!({
            "ariadne_session": std::env::var("ARIADNE_SESSION_ID").ok(),
            "codex_mode": std::env::var("INITIAL_AGENT_MODE").ok(),
            "codex_config": std::env::var("CODEX_CONFIG").ok(),
            "openspec_telemetry": std::env::var("OPENSPEC_TELEMETRY").ok(),
            "claude": claude_environment(),
            "argv": agent_args,
        }),
    );
    if let Some(line) = script.get("stderr").and_then(Value::as_str) {
        eprintln!("{line}");
    }

    let writer = if script
        .get("writer_child")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && std::env::var("ARIADNE_SESSION_ID").is_ok()
    {
        let linger = script
            .get("writer_linger_secs")
            .and_then(Value::as_u64)
            .unwrap_or(30);
        let exe = std::env::current_exe().expect("current_exe");
        let mut child = Command::new(exe)
            .args(["--writer-linger", &linger.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn writer child");
        let pid = child.id();
        let child_stdin = child.stdin.take();
        std::fs::write(format!("{}.writer", pid_file.display()), pid.to_string())
            .expect("write writer pid");
        Some(WriterChild {
            pid,
            _child: child,
            _stdin: child_stdin,
        })
    } else {
        None
    };

    #[cfg(unix)]
    set_stdin_blocking();

    let options = script
        .get("config_options")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let prompts = script
        .get("prompts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into();
    let steers = script
        .get("steers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into();

    let mut state = StubState {
        script,
        log_path,
        pid_file,
        options,
        prompts,
        steers,
        late_answers: Vec::new(),
        permissions: 0,
        elicitations: 0,
        writer,
        stdin_buf: Vec::new(),
        stdin_closed: false,
        authenticated: false,
    };

    loop {
        let message = state.read_message();
        let Some(obj) = message.as_object() else {
            continue;
        };
        if !obj.contains_key("method") || !obj.contains_key("id") {
            continue;
        }
        let method = obj
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if state
            .script
            .get("silent_methods")
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(method.as_str())))
        {
            continue;
        }
        let id = obj["id"].clone();
        match state.respond(&message) {
            Ok(result) => {
                send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
                if method == "session/new" {
                    let sid = state.session_id();
                    let new_updates = state
                        .script
                        .get("new_updates")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    send_updates(&sid, &new_updates);
                }
                if method == "session/prompt" {
                    state.send_late_answers("turn_end");
                    state.send_between_turn_updates();
                }
            }
            Err(failure) => {
                let mut error = Map::new();
                error.insert("code".into(), json!(failure.code));
                error.insert("message".into(), json!(failure.message));
                if let Some(data) = failure.data {
                    error.insert("data".into(), data);
                }
                send(&json!({"jsonrpc": "2.0", "id": id, "error": Value::Object(error)}));
            }
        }
    }
}

fn parse_invocation(args: &[String]) -> (i32, PathBuf, Vec<String>) {
    if args.get(1).map(String::as_str) == Some("--script") && args.len() >= 4 {
        let parent: i32 = args[2].parse().expect("parent pid");
        let script = PathBuf::from(&args[3]);
        return (parent, script, args[4..].to_vec());
    }
    let invoked = PathBuf::from(&args[0]);
    let resolved = if invoked.components().count() > 1 {
        invoked
    } else {
        find_on_path(&args[0]).unwrap_or(invoked)
    };
    let dir = find_script_dir(&resolved).unwrap_or_else(|| {
        panic!(
            "cannot find acp-script.json next to invocation {:?}",
            resolved
        )
    });
    let parent: i32 = std::fs::read_to_string(dir.join("acp-parent-pid"))
        .expect("read acp-parent-pid")
        .trim()
        .parse()
        .expect("parse acp-parent-pid");
    (parent, dir.join("acp-script.json"), args[1..].to_vec())
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn find_script_dir(invoked: &Path) -> Option<PathBuf> {
    let mut current = invoked.parent();
    for _ in 0..6 {
        let dir = current?;
        if dir.join("acp-script.json").exists() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

#[cfg(unix)]
fn parent_alive(parent: i32, relay_parent: bool) -> bool {
    let ppid = rustix::process::getppid()
        .map(rustix::process::Pid::as_raw_nonzero)
        .map(std::num::NonZeroI32::get)
        .unwrap_or(0);
    if ppid != parent && !relay_parent {
        return false;
    }
    let Some(pid) = rustix::process::Pid::from_raw(parent) else {
        return false;
    };
    rustix::process::test_kill_process(pid).is_ok()
}

#[cfg(not(unix))]
fn parent_alive(_parent: i32, _relay_parent: bool) -> bool {
    true
}

#[cfg(unix)]
fn set_stdin_blocking() {
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
    let stdin = rustix::stdio::stdin();
    if let Ok(flags) = fcntl_getfl(stdin)
        && flags.contains(OFlags::NONBLOCK)
    {
        let _ = fcntl_setfl(stdin, flags & !OFlags::NONBLOCK);
    }
}

#[cfg(unix)]
struct StdinNonblockGuard {
    original: Option<rustix::fs::OFlags>,
}

#[cfg(unix)]
impl StdinNonblockGuard {
    fn enter() -> Self {
        use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
        let stdin = rustix::stdio::stdin();
        let original = fcntl_getfl(stdin).ok();
        if let Some(flags) = original {
            let _ = fcntl_setfl(stdin, flags | OFlags::NONBLOCK);
        }
        Self { original }
    }
}

#[cfg(unix)]
impl Drop for StdinNonblockGuard {
    fn drop(&mut self) {
        if let Some(flags) = self.original {
            let _ = rustix::fs::fcntl_setfl(rustix::stdio::stdin(), flags);
        }
    }
}

#[cfg(not(unix))]
struct StdinNonblockGuard;

#[cfg(not(unix))]
impl StdinNonblockGuard {
    fn enter() -> Self {
        Self
    }
}

#[cfg(unix)]
fn close_stdin_fd() {
    if let Ok(dev_null) = File::open("/dev/null") {
        let _ = rustix::stdio::dup2_stdin(&dev_null);
    }
}

#[cfg(not(unix))]
fn close_stdin_fd() {}

fn alive(pid: u32) -> bool {
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output();
    let Ok(output) = output else {
        return false;
    };
    let state = String::from_utf8_lossy(&output.stdout);
    let state = state.trim();
    !state.is_empty() && !state.starts_with('Z')
}

fn append_json_line(path: &Path, value: &Value) {
    let mut line = serde_json::to_string(value).expect("serialize json line");
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open log file");
    file.write_all(line.as_bytes()).expect("write log line");
}

fn send(value: &Value) {
    let mut line = serde_json::to_string(value).expect("serialize response");
    line.push('\n');
    let mut stdout = io::stdout().lock();
    stdout.write_all(line.as_bytes()).expect("write stdout");
    stdout.flush().expect("flush stdout");
}

fn send_updates(session: &str, updates: &[Value]) {
    for update in updates {
        let mut update = update.clone();
        let under = update
            .as_object_mut()
            .and_then(|map| map.remove("as_session"))
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| session.to_string());
        send(&json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": under, "update": update},
        }));
    }
}

impl StubState {
    fn session_id(&self) -> String {
        self.script
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("stub-session")
            .to_string()
    }

    fn log_message(&self, message: &Value) {
        let mut logged = message.clone();
        if let Some(map) = logged.as_object_mut() {
            map.insert(
                "ariadne_session".into(),
                match std::env::var("ARIADNE_SESSION_ID") {
                    Ok(id) => Value::String(id),
                    Err(_) => Value::Null,
                },
            );
        }
        append_json_line(&self.log_path, &logged);
    }

    fn parse_logged_line(&self, line: &str) -> Value {
        let message: Value = serde_json::from_str(line).expect("parse incoming json");
        self.log_message(&message);
        message
    }

    fn drain_stdin_available(&mut self) -> bool {
        let mut chunk = [0u8; 4096];
        let mut stdin = io::stdin().lock();
        loop {
            match stdin.read(&mut chunk) {
                Ok(0) => return true,
                Ok(n) => self.stdin_buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return false,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return true,
            }
        }
    }

    fn pop_buffered_line(&mut self) -> Option<String> {
        let pos = self.stdin_buf.iter().position(|&b| b == b'\n')?;
        let line: Vec<u8> = self.stdin_buf.drain(..=pos).collect();
        Some(String::from_utf8_lossy(&line).into_owned())
    }

    fn finish_eof(&mut self) -> Value {
        if !self.stdin_buf.is_empty() {
            let rest = String::from_utf8_lossy(&self.stdin_buf).into_owned();
            self.stdin_buf.clear();
            return self.parse_logged_line(&rest);
        }
        std::process::exit(0);
    }

    fn try_read_message(&mut self) -> Option<Value> {
        if self.stdin_closed {
            return None;
        }
        if let Some(line) = self.pop_buffered_line() {
            return Some(self.parse_logged_line(&line));
        }
        let eof = self.drain_stdin_available();
        if let Some(line) = self.pop_buffered_line() {
            return Some(self.parse_logged_line(&line));
        }
        if eof {
            return Some(self.finish_eof());
        }
        None
    }

    fn read_message(&mut self) -> Value {
        if self.stdin_closed {
            loop {
                std::thread::park();
            }
        }
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(line) = self.pop_buffered_line() {
                return self.parse_logged_line(&line);
            }
            let read_result = {
                let mut stdin = io::stdin().lock();
                stdin.read(&mut chunk)
            };
            match read_result {
                Ok(0) => return self.finish_eof(),
                Ok(n) => self.stdin_buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return self.finish_eof(),
            }
        }
    }

    fn cancelled_meanwhile(&mut self) -> bool {
        if self.stdin_closed {
            return false;
        }
        let _nonblocking = StdinNonblockGuard::enter();
        while let Some(message) = self.try_read_message() {
            if message.get("method").and_then(Value::as_str) == Some("session/cancel") {
                return true;
            }
            if message.get("method").and_then(Value::as_str) == Some("_session/steering") {
                self.answer_steer(&message);
            }
        }
        false
    }

    /// Answer one `_session/steering` with the next entry of `steers`: its
    /// `before` updates, its `result` or its `error`, then its `after`
    /// updates. An entry with neither answer gets none. `wait_for` holds the
    /// answer until that file exists, and `answer_at` until the turn has
    /// ended (`turn_end`) or the next one starts (`next_turn`).
    fn answer_steer(&mut self, request: &Value) {
        let sid = self.session_id();
        let steer = self.steers.pop_front().unwrap_or_default();
        let updates = |key: &str| steer[key].as_array().cloned().unwrap_or_default();
        if let Some(held) = steer["wait_for"].as_str() {
            while !Path::new(held).exists() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        send_updates(&sid, &updates("before"));
        for key in ["result", "error"] {
            if let Some(answer) = steer.get(key) {
                let mut response = json!({"jsonrpc": "2.0", "id": request["id"]});
                response[key] = answer.clone();
                match steer["answer_at"].as_str() {
                    Some(at) => self.late_answers.push((at.to_string(), response)),
                    None => send(&response),
                }
            }
        }
        send_updates(&sid, &updates("after"));
    }

    fn send_late_answers(&mut self, now: &str) {
        for (_, response) in self.late_answers.extract_if(.., |(at, _)| at == now) {
            send(&response);
        }
    }

    fn claim_writer(&self, session: &str, resumed: bool) -> Result<(), Failure> {
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        let lock = self
            .pid_file
            .parent()
            .expect("pid_file parent")
            .join(format!("writer-{session}"));
        let holder = std::fs::read_to_string(&lock)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        if resumed && holder.is_some_and(|h| h != writer.pid && alive(h)) {
            return Err(Failure {
                code: -32603,
                message: format!("thread {session} already has an active writer"),
                data: None,
            });
        }
        std::fs::write(&lock, writer.pid.to_string()).expect("write writer lock");
        Ok(())
    }

    fn send_between_turn_updates(&mut self) {
        let Some(between) = self
            .script
            .as_object_mut()
            .and_then(|m| m.remove("between_turn_updates"))
        else {
            return;
        };
        if let Some(marker) = between.get("wait_for").and_then(Value::as_str) {
            while !Path::new(marker).exists() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let sid = self.session_id();
        let updates = between
            .get("updates")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        send_updates(&sid, &updates);
    }

    fn respond(&mut self, request: &Value) -> Result<Value, Failure> {
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if self
            .script
            .get("unsupported_methods")
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(method)))
        {
            return Err(Failure {
                code: -32601,
                message: format!("method not supported: {method}"),
                data: None,
            });
        }
        if self.script["auth_required_at"] == method
            && !self.authenticated
            && !self.script["terminal_login_file"]
                .as_str()
                .is_some_and(|path| Path::new(path).exists())
        {
            return Err(Failure {
                code: -32000,
                message: "Authentication required".into(),
                data: None,
            });
        }
        let sid = self.session_id();
        match method {
            "authenticate" => {
                if request["params"]["methodId"] != "browser" {
                    return Err(Failure {
                        code: -32603,
                        message: "Login was declined".into(),
                        data: None,
                    });
                }
                self.authenticated = true;
                Ok(json!({}))
            }
            "initialize" => {
                let mut initialized = Map::new();
                initialized.insert(
                    "protocolVersion".into(),
                    self.script
                        .get("protocol_version")
                        .cloned()
                        .unwrap_or_else(|| json!(1)),
                );
                initialized.insert(
                    "agentCapabilities".into(),
                    self.script
                        .get("capabilities")
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                );
                if let Some(info) = self.script.get("agent_info") {
                    initialized.insert("agentInfo".into(), info.clone());
                }
                if let Some(meta) = self.script.get("initialize_meta") {
                    initialized.insert("_meta".into(), meta.clone());
                }
                if let Some(methods) = self.script.get("auth_methods") {
                    initialized.insert("authMethods".into(), methods.clone());
                }
                Ok(Value::Object(initialized))
            }
            "session/new" => {
                self.claim_writer(&sid, false)?;
                if let Some(held) = self.script.get("new_wait_for").and_then(Value::as_str) {
                    // Blocks until the test closes its end.
                    UnixStream::connect(held)
                        .and_then(|mut gate| gate.read_to_end(&mut Vec::new()))
                        .expect("wait on new_wait_for");
                }
                let mut opened = Map::new();
                opened.insert("sessionId".into(), json!(sid));
                opened.insert("configOptions".into(), Value::Array(self.options.clone()));
                if let Some(modes) = self.script.get("modes") {
                    opened.insert("modes".into(), modes.clone());
                }
                Ok(Value::Object(opened))
            }
            "session/load" | "session/resume" => {
                let wanted = request
                    .pointer("/params/sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let stored = self
                    .script
                    .get("stored_sessions")
                    .and_then(Value::as_array)
                    .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(wanted.as_str())));
                if !stored {
                    return Err(Failure {
                        code: -32001,
                        message: format!("unknown session {wanted}"),
                        data: None,
                    });
                }
                self.claim_writer(&wanted, true)?;
                let load_updates = self
                    .script
                    .get("load_updates")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                send_updates(&wanted, &load_updates);
                if let Some(held) = self.script.get("load_wait_for").and_then(Value::as_str) {
                    let _ = File::create(format!("{held}.reached"));
                    while !Path::new(held).exists() {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                let mut reopened = Map::new();
                reopened.insert("configOptions".into(), Value::Array(self.options.clone()));
                if let Some(modes) = self.script.get("modes") {
                    reopened.insert("modes".into(), modes.clone());
                }
                Ok(Value::Object(reopened))
            }
            "session/close" => Ok(json!({})),
            "session/set_config_option" => {
                let params = &request["params"];
                let value = params.get("value").cloned().unwrap_or(Value::Null);
                if let Some(hold) = self.script.get("hold_config_value")
                    && hold["value"] == value
                    && let Some(held) = hold["wait_for"].as_str()
                {
                    let _ = File::create(format!("{held}.reached"));
                    while !Path::new(held).exists() {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                if self
                    .script
                    .get("reject_config_value")
                    .is_some_and(|rej| rej == &value)
                {
                    return Err(Failure {
                        code: -32602,
                        message: "the agent refused the option".into(),
                        data: None,
                    });
                }
                let settled = value
                    .as_str()
                    .and_then(|v| {
                        self.script
                            .get("settle_config_values")
                            .and_then(Value::as_object)
                            .and_then(|m| m.get(v))
                            .cloned()
                    })
                    .unwrap_or(value);
                let config_id = params.get("configId");
                for option in &mut self.options {
                    if option.get("id") == config_id
                        && let Some(map) = option.as_object_mut()
                    {
                        map.insert("currentValue".into(), settled.clone());
                    }
                }
                Ok(json!({"configOptions": self.options}))
            }
            "session/set_mode" => {
                let mode = request["params"]["modeId"].clone();
                if self.script.get("modes").is_none()
                    || self.script.get("reject_mode").is_some_and(|r| r == &mode)
                {
                    return Err(Failure {
                        code: -32602,
                        message: "the agent refused the mode".into(),
                        data: None,
                    });
                }
                if let Some(modes) = self.script.get_mut("modes").and_then(Value::as_object_mut) {
                    modes.insert("currentModeId".into(), mode);
                }
                Ok(json!({}))
            }
            "session/prompt" => self.handle_prompt(request, &sid),
            _ => Err(Failure {
                code: -32601,
                message: format!("method not supported: {method}"),
                data: None,
            }),
        }
    }

    fn handle_prompt(&mut self, request: &Value, sid: &str) -> Result<Value, Failure> {
        self.send_late_answers("next_turn");
        let mut turn = self.prompts.pop_front().unwrap_or_else(|| json!({}));
        if let Some(error) = turn.get("error") {
            return Err(Failure {
                code: error["code"].as_i64().unwrap_or(-32603),
                message: error["message"].as_str().unwrap_or_default().to_string(),
                data: error.get("data").cloned(),
            });
        }
        let updates_first = turn
            .get("updates_first")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        send_updates(sid, &updates_first);

        if let Some(pairs) = turn
            .get("permission_by_prompt")
            .and_then(Value::as_array)
            .cloned()
        {
            let prompt_json =
                serde_json::to_string(request.pointer("/params/prompt").unwrap_or(&Value::Null))
                    .unwrap_or_default();
            for entry in pairs {
                if let Some(arr) = entry.as_array()
                    && arr.len() == 2
                    && let Some(marker) = arr[0].as_str()
                    && prompt_json.contains(marker)
                {
                    if let Some(map) = turn.as_object_mut() {
                        map.insert("permission".into(), arr[1].clone());
                    }
                    break;
                }
            }
        }

        if let Some(permission) = turn.get("permission").cloned() {
            self.permissions += 1;
            let mut req_perm = permission.as_object().cloned().unwrap_or_default();
            let perm_sid = turn
                .get("permission_session")
                .and_then(Value::as_str)
                .unwrap_or(sid);
            req_perm.insert("sessionId".into(), json!(perm_sid));
            send(&json!({
                "jsonrpc": "2.0",
                "id": format!("permission-{}", self.permissions),
                "method": "session/request_permission",
                "params": Value::Object(req_perm),
            }));
            let _ = self.read_message();
        }

        let mut stop_reason = turn
            .get("stop_reason")
            .and_then(Value::as_str)
            .unwrap_or("end_turn")
            .to_string();

        if let Some(elicitation) = turn.get("elicitation").cloned() {
            self.elicitations += 1;
            let mut asked = elicitation.as_object().cloned().unwrap_or_default();
            asked
                .entry("mode".to_string())
                .or_insert_with(|| json!("form"));
            asked.insert("sessionId".into(), json!(sid));
            let eid = format!("elicitation-{}", self.elicitations);
            send(&json!({
                "jsonrpc": "2.0",
                "id": eid,
                "method": "elicitation/create",
                "params": Value::Object(asked),
            }));
            if turn
                .get("withdraw_elicitation")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                send(&json!({
                    "jsonrpc": "2.0",
                    "method": "$/cancel_request",
                    "params": {"requestId": eid},
                }));
            }
            let reply = loop {
                let msg = self.read_message();
                if msg.get("id").and_then(Value::as_str) == Some(eid.as_str())
                    && msg.get("method").is_none()
                {
                    break msg;
                }
                if msg.get("method").and_then(Value::as_str) == Some("session/cancel") {
                    stop_reason = "cancelled".into();
                }
            };
            let result = reply.get("result").cloned().unwrap_or(Value::Null);
            let formatted = format!("answer: {}", canonical_json(&result));
            send_updates(
                sid,
                &[json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": formatted},
                })],
            );
        }

        let updates = turn
            .get("updates")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        send_updates(sid, &updates);

        let held = turn
            .get("wait_for_prompt")
            .and_then(Value::as_str)
            .is_none_or(|marker| {
                request
                    .pointer("/params/prompt")
                    .is_some_and(|prompt| prompt.to_string().contains(marker))
            });
        if let Some(wait_for) = turn
            .get("wait_for")
            .and_then(Value::as_str)
            .filter(|_| held)
            .map(str::to_string)
        {
            std::fs::write(format!("{wait_for}.reached"), "1").expect("write wait_for.reached");
            let mut late = turn.get("updates_when").cloned();
            let mut trigger_file: Option<String> = None;
            let mut trigger_updates: VecDeque<Value> = VecDeque::new();
            if let Some(trigger) = turn.get("updates_on_trigger") {
                trigger_file = trigger
                    .get("file")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(arr) = trigger.get("updates").and_then(Value::as_array) {
                    trigger_updates = arr.iter().cloned().collect();
                }
            }
            let ignore_cancel = turn
                .get("ignore_cancel")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            while !Path::new(&wait_for).exists() {
                if let Some(ref late_val) = late
                    && let Some(file) = late_val.get("file").and_then(Value::as_str)
                    && Path::new(file).exists()
                {
                    let late_updates = late_val
                        .get("updates")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    send_updates(sid, &late_updates);
                    late = None;
                }
                if let Some(ref file) = trigger_file
                    && !trigger_updates.is_empty()
                    && Path::new(file).exists()
                {
                    let _ = std::fs::remove_file(file);
                    if let Some(next_update) = trigger_updates.pop_front() {
                        send_updates(sid, &[next_update]);
                    }
                }
                if self.cancelled_meanwhile() && !ignore_cancel {
                    stop_reason = "cancelled".into();
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        if let Some(error) = turn.get("end_error") {
            return Err(Failure {
                code: error["code"].as_i64().unwrap_or(-32000),
                message: error["message"].as_str().unwrap_or_default().to_string(),
                data: None,
            });
        }
        if let Some(exit_code) = turn.get("exit").and_then(Value::as_i64) {
            std::process::exit(exit_code as i32);
        }
        if turn
            .get("close_stdin")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            close_stdin_fd();
            self.stdin_closed = true;
        }

        let mut response = Map::new();
        response.insert("stopReason".into(), json!(stop_reason));
        if let Some(meta) = turn.get("meta") {
            response.insert("_meta".into(), meta.clone());
        }
        if let Some(usage) = turn.get("usage") {
            response.insert("usage".into(), usage.clone());
        }
        if let Some(quota) = turn.get("quota") {
            response.insert("_meta".into(), json!({"quota": {"token_count": quota}}));
        }
        Ok(Value::Object(response))
    }
}

/// The variables that point Claude Code at a gateway, as this process got them.
fn claude_environment() -> Map<String, Value> {
    std::env::vars()
        .filter(|(name, _)| {
            name.starts_with("ANTHROPIC_")
                || name == "API_TIMEOUT_MS"
                || name == "CLAUDE_CODE_SUBAGENT_MODEL"
                || name == "CLAUDE_CODE_MAX_CONTEXT_TOKENS"
                || name == "CLAUDE_CODE_AUTO_COMPACT_WINDOW"
                || name == "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
        })
        .map(|(name, value)| (name, Value::String(value)))
        .collect()
}

/// Format JSON with sorted object keys and Python's `, ` / `: ` separators so
/// elicitation echo strings match `json.dumps(..., sort_keys=True)`.
fn canonical_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap(),
                        canonical_json(&map[k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", parts.join(", "))
        }
        other => serde_json::to_string(other).unwrap(),
    }
}
