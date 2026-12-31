//! A scriptable stub of `ssh`, as test support (hosts).
//!
//! [`stub_ssh`] links a shared launcher as `ssh`. Each run logs its pid and
//! arguments, then answers from a JSON script, an object with:
//!
//! - `forward`: listen on the `-L` port and relay each connection to the
//!   `-L` remote, a unix socket path or a TCP `host:port`, as `ssh` does.
//! - `until`: a file whose creation ends the run. Without it a forward runs
//!   until it is killed, and a run that does not forward ends at once.
//! - `stderr` and `exit`: what the run writes and exits with when it ends.
//! - `signal`: end with this signal after writing stderr, instead of an exit code.
//! - `home`: a run with no `-L`, which asks for the far `$HOME`, prints this
//!   and exits 0. `home_stderr` and `home_exit` make it write and exit with
//!   those instead, and `home_hang` makes it write `home_stderr`, then wait
//!   until it is killed.
//! - `connect_stderr`: what a forward writes to stderr when its far end refuses.
//! - `hold_reaping`: keep the killed forward as a zombie until this file exists.
//! - `ssh_config`: the lines a `-G` run prints, as `ssh -G` prints the
//!   configuration it resolves. Without it a `-G` run prints nothing.
//!
//! `service_pid` in `setup` is the pid the user service runs, 4242 unless
//! set. `stray_pid` is another daemon that answers on the worker socket
//! until a stop of it, which `stray-stops` under the home lists; with
//! `stray_stays` it outlives that stop.
//! `runtime_bash` in `setup` substitutes the Bash path to model a missing runtime supervisor.
//! `runtime_disconnect` in `setup` names a FIFO. A runtime command closes its stdin
//! when that FIFO reaches EOF, after the test observes an active download.
//!
//! A `setup` script runs the command in a stub login shell. Its `path` is the PATH of
//! `-lc`. `interactive_path` is the PATH of `-ilc`, and `interactive` is `fail`,
//! `unmarked` or `empty` for an interactive shell that fails, prints no markers or prints an empty PATH.
//!
//! A `setup` run is answered by the launcher itself, in the shell, when the
//! script holds only keys that `fast_env` lists: a python start costs more
//! than the whole run, and a setup makes dozens of runs. The launcher logs
//! the run as the stub does. Unrecognized keys send every run to python.
//! Python also handles maintenance, stray-process stops, repository fixture
//! commands and runtime commands that need a disconnect or a missing Bash.
//!
//! [`super::HarnessBuilder::ssh`] points the daemon's `ssh_bin` at it.

use std::path::PathBuf;

use serde_json::Value;

pub(crate) struct StubSsh {
    pub ssh: String,
    log: PathBuf,
    _dir: tempfile::TempDir,
}

/// One run of the stub, as it logged it.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    pub pid: u32,
    pub reaper: Option<u32>,
    pub args: Vec<String>,
}

impl StubSsh {
    /// Every published run, ordered by its immutable record modification time.
    pub(crate) fn runs(&self) -> Vec<Run> {
        let mut records: Vec<_> = std::fs::read_dir(&self.log)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "record"))
            .map(|path| (std::fs::metadata(&path).unwrap().modified().unwrap(), path))
            .collect();
        records.sort();
        records
            .into_iter()
            .map(|(_, path)| std::fs::read_to_string(path).unwrap())
            .map(|line| {
                if let Some(fast) = line.strip_prefix('#') {
                    return fast_run(fast);
                }
                let run: Value = serde_json::from_str(&line).unwrap();
                Run {
                    pid: run["pid"].as_u64().unwrap() as u32,
                    reaper: run["reaper"].as_u64().map(|pid| pid as u32),
                    args: serde_json::from_value(run["args"].clone()).unwrap(),
                }
            })
            .collect()
    }
}

/// The launcher's record holds the pid and arguments, separated by ASCII
/// Unit Separator. Both writers publish their whole record by atomic rename.
fn fast_run(line: &str) -> Run {
    let mut fields = line.split('\x1f');
    Run {
        pid: fields.next().unwrap().parse().unwrap(),
        reaper: None,
        args: fields.map(String::from).collect(),
    }
}

/// The shell text of one value, single-quoted.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// What the launcher needs to answer a `setup` run without python, as shell
/// assignments. `None` where the script asks for more than that does: those
/// runs go to python as before.
fn fast_env(script: &Value) -> Option<String> {
    let setup = script.get("setup")?.as_object()?;
    if script.get("hold_reaping").is_some() {
        return None;
    }
    const KNOWN: [&str; 19] = [
        "home",
        "path",
        "os",
        "arch",
        "interactive",
        "interactive_path",
        "shell_fail",
        "banner",
        "suffix",
        "missing_markers",
        "fail_service",
        "inherited_path",
        "maintenance_fixture",
        "replacement_maintenance",
        "worker_maintenance",
        "repository_fixture",
        "runtime_bash",
        "runtime_disconnect",
        "service_pid",
    ];
    if setup.keys().any(|key| !KNOWN.contains(&key.as_str())) {
        return None;
    }
    let text = |key: &str, default: &str| -> Option<String> {
        match setup.get(key) {
            None => Some(default.to_string()),
            Some(Value::String(text)) => Some(text.clone()),
            Some(_) => None,
        }
    };
    let flag = |key: &str| match setup.get(key) {
        Some(Value::Bool(true)) => "1",
        _ => "0",
    };
    let home = text("home", "")?;
    let service_pid = match setup.get("service_pid") {
        None => 4242,
        Some(value) => value.as_u64()?,
    };
    let mut env = String::new();
    let mut set = |name: &str, value: &str| env.push_str(&format!("{name}={}\n", quoted(value)));
    set("separator", "\x1f");
    set("home", &home);
    set("service_pid", &service_pid.to_string());
    set("ARIADNE_SETUP_LOGIN_PATH", &text("path", "/usr/bin:/bin")?);
    set("ARIADNE_SETUP_INTERACTIVE", &text("interactive", "")?);
    set(
        "ARIADNE_SETUP_INTERACTIVE_PATH",
        &text("interactive_path", "")?,
    );
    set("ARIADNE_SETUP_SHELL_FAIL", flag("shell_fail"));
    set("ARIADNE_SETUP_SHELL_BANNER", &text("banner", "")?);
    set("ARIADNE_SETUP_SHELL_SUFFIX", &text("suffix", "")?);
    set("ARIADNE_SETUP_NO_MARKERS", flag("missing_markers"));
    set("ARIADNE_SETUP_OS", &text("os", "Linux")?);
    set("ARIADNE_SETUP_ARCH", &text("arch", "x86_64")?);
    set("ARIADNE_SETUP_SERVICE_FAIL", &text("fail_service", "")?);
    let flag_default_true = |key: &str| match setup.get(key) {
        Some(Value::Bool(false)) => "0",
        _ => "1",
    };
    set("maintenance_fixture", flag("maintenance_fixture"));
    set(
        "replacement_maintenance",
        flag_default_true("replacement_maintenance"),
    );
    set(
        "worker_maintenance",
        flag_default_true("worker_maintenance"),
    );
    // Only repository list and registration need the Python fixture.
    let fixture = setup.contains_key("repository_fixture");
    set("repo_fixture", if fixture { "1" } else { "0" });
    let special_runtime =
        setup.contains_key("runtime_bash") || !text("runtime_disconnect", "")?.is_empty();
    set("special_runtime", if special_runtime { "1" } else { "0" });
    // The launcher prefixes its own directory to this.
    match setup.get("inherited_path") {
        None => env.push_str("inherited=$PATH\n"),
        Some(Value::String(path)) => env.push_str(&format!("inherited={}\n", quoted(path))),
        Some(_) => return None,
    }
    Some(env)
}

/// Write the stub into a directory of its own, answering from `script`.
pub(crate) fn stub_ssh(script: Value) -> StubSsh {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("ssh-runs")).unwrap();
    let script_file = dir.path().join("ssh-script.json");
    assert!(script.is_object(), "an ssh script is an object");
    std::fs::write(&script_file, script.to_string()).unwrap();
    std::fs::write(
        dir.path().join("ssh-parent-pid"),
        std::process::id().to_string(),
    )
    .unwrap();
    std::os::unix::fs::symlink(super::shared_script(STUB), dir.path().join("ssh-stub.py")).unwrap();
    if let Some(env) = fast_env(&script) {
        std::fs::write(dir.path().join("ssh-fast.env"), env).unwrap();
    }
    let service = super::shared_script(
        "#!/bin/sh\ncase ${0##*/} in uname) case $1 in -s) echo \"$ARIADNE_SETUP_OS\";; -m) echo \"$ARIADNE_SETUP_ARCH\";; esac;; *) [ ! -e \"$ARIADNE_SETUP_SERVICE_FAIL\" ] || exit 1; case ${0##*/} in loginctl) echo yes;; esac;; esac\n",
    );
    let service_bin = dir.path().join("service-bin");
    std::fs::create_dir_all(&service_bin).unwrap();
    for tool in ["systemctl", "launchctl", "loginctl", "uname"] {
        std::os::unix::fs::symlink(&service, service_bin.join(tool)).unwrap();
    }
    let shell = super::shared_script(
        "#!/bin/sh\ncase \"$1\" in -lc) ;; -ilc) [ \"$ARIADNE_SETUP_INTERACTIVE\" != fail ] || exit 1;; *) exit 1;; esac\n[ \"$ARIADNE_SETUP_SHELL_FAIL\" != 1 ] || exit 1\nprintf '%s' \"$ARIADNE_SETUP_SHELL_BANNER\"\nif [ \"$ARIADNE_SETUP_NO_MARKERS\" = 1 ]; then printf '%s' \"$ARIADNE_SETUP_LOGIN_PATH\"; exit 0; fi\nPATH=$ARIADNE_SETUP_LOGIN_PATH\nif [ \"$1\" = -ilc ]; then\n    case \"$ARIADNE_SETUP_INTERACTIVE\" in\n        unmarked) printf '%s' \"$ARIADNE_SETUP_INTERACTIVE_PATH\"; exit 0;;\n        empty) PATH=;;\n        *) [ -z \"$ARIADNE_SETUP_INTERACTIVE_PATH\" ] || PATH=$ARIADNE_SETUP_INTERACTIVE_PATH;;\n    esac\nfi\nexport PATH\n[ -n \"$ARIADNE_SETUP_SHELL_SUFFIX\" ] || exec /bin/sh -c \"$2\"\n/bin/sh -c \"$2\"\nresult=$?\nprintf '%s' \"$ARIADNE_SETUP_SHELL_SUFFIX\"\nexit \"$result\"\n",
    );
    std::os::unix::fs::symlink(shell, dir.path().join("login-shell")).unwrap();
    let launcher = super::shared_script(LAUNCHER);
    let bin = dir.path().join("ssh");
    std::os::unix::fs::symlink(&launcher, &bin).unwrap();
    StubSsh {
        ssh: bin.display().to_string(),
        log: dir.path().join("ssh-runs"),
        _dir: dir,
    }
}

/// What the daemon runs: the stub beside the link. A `setup` run that the
/// script needs nothing special for is answered here, in the shell, as
/// python starts slower than the whole run costs: every `ssh` call of a
/// setup pays it. The rest goes to python.
const LAUNCHER: &str = r#"#!/bin/sh
dir=${0%/*}
if [ -f "$dir/ssh-fast.env" ]; then
    tty=0; probe=0
    for arg in "$@"; do
        case $arg in -T) tty=1;; -G) probe=1;; esac
    done
    for last in "$@"; do :; done
    if [ $tty = 1 ] && [ $probe = 0 ]; then
        . "$dir/ssh-fast.env"
        slow=0
        case $last in
            *"-o comm="*) slow=1;;
            *" repo ls"*|*" repo add"*) slow=$repo_fixture;;
        esac
        case $last in
            *"bounded provide"*|*/bin/bash*)
                [ "$special_runtime" = 0 ] || slow=1;;
        esac
        record='#'$$
        for arg do
            case $arg in *"$separator"*) slow=1; break;; esac
            record=$record$separator$arg
        done
        if [ $slow = 0 ]; then
            # Publish only complete records. Concurrent writers use separate files.
            seq=0
            while :; do
                pending="$dir/ssh-runs/pending.$$.$seq"
                if [ -e "$pending" ] || [ -L "$pending" ] || [ -e "$pending.record" ] || [ -L "$pending.record" ]; then
                    seq=$((seq + 1))
                    continue
                fi
                set -C
                if true > "$pending"; then
                    set +C
                    break
                fi
                set +C
                if [ -e "$pending" ] || [ -L "$pending" ]; then
                    seq=$((seq + 1))
                    continue
                fi
                exit 1
            done
            if ! printf '%s' "$record" > "$pending" || ! mv "$pending" "$pending.record"; then
                rm -f "$pending"
                exit 1
            fi
            if [ "$maintenance_fixture" = 1 ]; then
                case $last in
                    *--maintenance-protocol*)
                        [ "$replacement_maintenance" = 1 ] || exit 2
                        echo 1
                        exit 0;;
                    *"daemon maintenance"*)
                        [ "$worker_maintenance" = 1 ] || exit 2
                        case $last in
                            *"--active true"*|*"--active 'true'"*)
                                : > "$home/maintenance-held"
                                if [ -e "$home/idle" ]; then
                                    echo '{"active":true,"ready":true}'
                                else
                                    echo '{"active":true,"ready":false}'
                                fi
                                exit 0;;
                            *"--active "*)
                                : > "$home/maintenance-resumed"
                                echo '{"active":false,"ready":true}'
                                exit 0;;
                            *)
                                echo '{"active":false,"ready":false}'
                                exit 0;;
                        esac;;
                esac
            fi
            case $last in
                *MainPID*|*"pid = "*) echo "$service_pid"; exit 0;;
                *"daemon status"*) printf '{"status": "ok", "pid": %s}\n' "$service_pid"; exit 0;;
            esac
            export HOME="$home" PATH="$dir/service-bin:$inherited" SHELL="$dir/login-shell" \
                ARIADNE_SETUP_LOGIN_PATH ARIADNE_SETUP_INTERACTIVE ARIADNE_SETUP_INTERACTIVE_PATH \
                ARIADNE_SETUP_SHELL_FAIL ARIADNE_SETUP_SHELL_BANNER ARIADNE_SETUP_SHELL_SUFFIX \
                ARIADNE_SETUP_NO_MARKERS ARIADNE_SETUP_OS ARIADNE_SETUP_ARCH ARIADNE_SETUP_SERVICE_FAIL
            exec /bin/sh -c "$last"
        fi
    fi
fi
IFS= read -r parent < "$dir/ssh-parent-pid"
exec python3 -S "$dir/ssh-stub.py" "$parent" "$dir" "$@"
"#;

const STUB: &str = r#"
import json, os, sys, threading, time

parent, dir, args = int(sys.argv[1]), sys.argv[2], sys.argv[3:]
def orphaned():
    # Ends with the test process, however that one ends.
    while True:
        try:
            os.kill(parent, 0)
        except OSError:
            os._exit(0)
        time.sleep(0.2)
script = json.load(open(os.path.join(dir, "ssh-script.json")))
reaper = None
if script.get("hold_reaping"):
    reaper = os.getpid()
    child = os.fork()
    if child:
        # Model a reaper outside the forward's group, as init would be.
        os.setpgid(0, 0)
        while not os.path.exists(script["hold_reaping"]):
            try:
                os.kill(parent, 0)
            except OSError:
                try:
                    os.kill(child, 9)
                except OSError:
                    pass
                break
            time.sleep(0.01)
        os.waitpid(child, 0)
        os._exit(0)
threading.Thread(target=orphaned, daemon=True).start()

import tempfile
with tempfile.NamedTemporaryFile(mode="w", dir=os.path.join(dir, "ssh-runs"), prefix="pending.", delete=False) as f:
    json.dump({"pid": os.getpid(), "args": args, "reaper": reaper}, f)
os.replace(f.name, f.name + ".record")

def end():
    sys.stderr.write(script.get("stderr", ""))
    sys.stderr.flush()
    if script.get("signal"):
        os.kill(os.getpid(), script["signal"])
    os._exit(script.get("exit", 255))

if "-G" in args:
    for line in script.get("ssh_config", []):
        print(line)
    sys.exit(0)

if "-T" in args and script.get("setup"):
    setup = script["setup"]
    command = args[-1]
    if "runtime_bash" in setup:
        command = command.replace("/bin/bash", setup["runtime_bash"])
    if setup.get("maintenance_fixture") and "--maintenance-protocol" in command:
        if not setup.get("replacement_maintenance", True):
            sys.exit(2)
        print("1")
        sys.exit(0)
    if setup.get("maintenance_fixture") and "daemon maintenance" in command:
        import shlex
        if not setup.get("worker_maintenance", True):
            sys.exit(2)
        parts = shlex.split(shlex.split(command)[2])
        if "--active" not in parts:
            print('{"active":false,"ready":false}')
        elif parts[parts.index("--active") + 1] == "true":
            open(os.path.join(setup["home"], "maintenance-held"), "w").close()
            print(json.dumps({"active": True, "ready": os.path.exists(os.path.join(setup["home"], "idle"))}))
        else:
            open(os.path.join(setup["home"], "maintenance-resumed"), "w").close()
            print('{"active":false,"ready":true}')
        sys.exit(0)
    if "repository_fixture" in setup:
        import shlex
        parts = shlex.split(shlex.split(command)[2])
        state = os.path.join(setup["home"], "worker-repositories.json")
        if "repo" in parts and "ls" in parts:
            print(open(state).read() if os.path.exists(state) else "[]")
            sys.exit(0)
        if "repo" in parts and "add" in parts:
            if os.path.exists(os.path.join(setup["home"], "fail-registration")):
                sys.exit(1)
            repository = dict(setup["repository_fixture"])
            repository["id"] = "worker-repository"
            repository["path"] = parts[parts.index("add") + 1]
            with open(state, "w") as output:
                json.dump([repository], output)
            print(json.dumps(repository))
            sys.exit(0)
    if "uname -s" in command and "raw_path" in setup:
        print(setup.get("os", "Linux"))
        print(setup.get("arch", "x86_64"))
        print(setup["home"])
        sys.stdout.write(setup["raw_path"])
        sys.exit(0)
    # The user service runs `service_pid`. Whatever answers on the socket
    # is `stray_pid` until a stop of it, and the service's process after it;
    # with `stray_stays` the stray outlives its stop.
    service_pid = setup.get("service_pid", 4242)
    stopped = os.path.join(setup["home"], "stray-stopped")
    if "MainPID" in command or "pid = " in command:
        print(service_pid)
        sys.exit(0)
    if "-o comm=" in command:
        with open(os.path.join(setup["home"], "stray-stops"), "a") as stops:
            stops.write(command.split("pid=", 1)[1].split()[0] + "\n")
        if not setup.get("stray_stays"):
            open(stopped, "w").close()
        sys.exit(0)
    if "daemon status" in command:
        if setup.get("health_failure"):
            sys.exit(1)
        stray = setup.get("stray_pid")
        answering = stray if stray and not os.path.exists(stopped) else service_pid
        print(json.dumps({"status": "ok", "pid": answering}))
        sys.exit(0)
    env = {**os.environ, "HOME": setup["home"],
           "PATH": os.path.join(dir, "service-bin") + os.pathsep + setup.get("inherited_path", os.environ["PATH"]),
           "SHELL": os.path.join(dir, "login-shell"),
           "ARIADNE_SETUP_LOGIN_PATH": setup.get("path", "/usr/bin:/bin"),
           "ARIADNE_SETUP_INTERACTIVE": setup.get("interactive", ""),
           "ARIADNE_SETUP_INTERACTIVE_PATH": setup.get("interactive_path", ""),
           "ARIADNE_SETUP_SHELL_FAIL": "1" if setup.get("shell_fail") else "0",
           "ARIADNE_SETUP_SHELL_BANNER": setup.get("banner", ""),
           "ARIADNE_SETUP_SHELL_SUFFIX": setup.get("suffix", ""),
           "ARIADNE_SETUP_NO_MARKERS": "1" if setup.get("missing_markers") else "0",
           "ARIADNE_SETUP_OS": setup.get("os", "Linux"),
           "ARIADNE_SETUP_ARCH": setup.get("arch", "x86_64"),
           "ARIADNE_SETUP_SERVICE_FAIL": setup.get("fail_service", "")}
    if setup.get("runtime_disconnect") and "bounded provide" in command:
        import subprocess
        child = subprocess.Popen(command, shell=True, env=env, stdin=subprocess.PIPE)
        # Model remote stdin closing after the test observes an active download.
        with open(setup["runtime_disconnect"], "rb") as gate:
            gate.read()
        child.stdin.close()
        sys.exit(child.wait())
    # The shell takes this process over, so a call costs one start, not two.
    os.execve("/bin/sh", ["sh", "-c", command], env)

if "-L" not in args and ("home" in script or script.get("home_hang")):
    sys.stderr.write(script.get("home_stderr", ""))
    sys.stderr.flush()
    if script.get("home_hang"):
        # Block until killed, with no clock.
        threading.Event().wait()
    sys.stdout.write(script.get("home", ""))
    sys.stdout.flush()
    os._exit(script.get("home_exit", 0))

if not script.get("forward"):
    end()

# Only a forward needs sockets; importing them costs more than the rest of
# the start, and every ssh call of a setup pays that.
import socket
bind, port, remote = args[args.index("-L") + 1].split(":", 2)
listener = socket.socket()
listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listener.bind((bind, int(port)))
listener.listen(64)

def target():
    if remote.startswith("/"):
        s = socket.socket(socket.AF_UNIX)
        s.connect(remote)
    else:
        host, _, p = remote.rpartition(":")
        s = socket.create_connection((host, int(p)))
    return s

def pump(src, dst):
    try:
        while True:
            data = src.recv(65536)
            if not data:
                break
            dst.sendall(data)
    except OSError:
        pass
    for s in (src, dst):
        try:
            s.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

def serve():
    while True:
        conn, _ = listener.accept()
        try:
            far = target()
        except OSError:
            sys.stderr.write(script.get("connect_stderr", ""))
            sys.stderr.flush()
            conn.close()
            continue
        threading.Thread(target=pump, args=(conn, far), daemon=True).start()
        threading.Thread(target=pump, args=(far, conn), daemon=True).start()
threading.Thread(target=serve, daemon=True).start()

until = script.get("until")
while not until or not os.path.exists(until):
    time.sleep(0.02)
end()
"#;

#[tokio::test]
async fn concurrent_log_records_remain_complete_while_they_are_published() {
    let ssh = stub_ssh(serde_json::json!({"setup":{"home":"/tmp","os":"Linux"}}));
    let payloads: Vec<_> = (0..8)
        .map(|i| format!("record-{i}-{}", "x".repeat(32_000)))
        .collect();
    let writes = futures_util::future::join_all(payloads.iter().map(|payload| async {
        tokio::process::Command::new(&ssh.ssh)
            .kill_on_drop(true)
            .args(["-T", payload.as_str(), "true"])
            .output()
            .await
            .unwrap()
    }));
    tokio::pin!(writes);
    loop {
        ssh.runs();
        tokio::select! {
            results = &mut writes => { assert!(results.iter().all(|r| r.status.success())); break; },
            () = tokio::task::yield_now() => {},
        }
    }
    let runs = ssh.runs();
    assert_eq!(runs.len(), payloads.len());
    for payload in &payloads {
        assert_eq!(runs.iter().filter(|r| r.args.contains(payload)).count(), 1);
    }
}

#[tokio::test]
async fn permanent_log_write_errors_fail_promptly_instead_of_spinning() {
    use std::os::unix::fs::PermissionsExt;

    let ssh = stub_ssh(serde_json::json!({"setup":{"home":"/tmp","os":"Linux"}}));
    std::fs::set_permissions(&ssh.log, std::fs::Permissions::from_mode(0o500)).unwrap();
    let enforce_mode = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(ssh.log.join("probe"))
        .is_err();
    if !enforce_mode {
        // Root ignores 0500; remove the directory so writes still fail permanently.
        std::fs::remove_dir_all(&ssh.log).unwrap();
    }
    let out = tokio::time::timeout(
        super::TIMEOUT,
        tokio::process::Command::new(&ssh.ssh)
            .kill_on_drop(true)
            .args(["-T", "target", "daemon status"])
            .output(),
    )
    .await
    .expect("launcher must exit promptly on permanent log write errors")
    .unwrap();
    if enforce_mode {
        std::fs::set_permissions(&ssh.log, std::fs::Permissions::from_mode(0o700)).unwrap();
    } else {
        std::fs::create_dir(&ssh.log).unwrap();
    }
    assert!(
        !out.status.success(),
        "launcher must fail when logging fails"
    );
    assert!(
        !out.stderr.is_empty(),
        "launcher must report the log write error on stderr"
    );
    let recovered = tokio::time::timeout(
        super::TIMEOUT,
        tokio::process::Command::new(&ssh.ssh)
            .kill_on_drop(true)
            .args(["-T", "target", "daemon status"])
            .output(),
    )
    .await
    .expect("launcher must succeed once the log directory is writable")
    .unwrap();
    assert!(recovered.status.success());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unpublished_record_waits_without_hiding_completed_runs() {
        let stub = stub_ssh(serde_json::json!({"exit": 0}));
        let complete = b"{\"pid\":7,\"args\":[\"completed\"],\"reaper\":null}";
        std::fs::write(stub.log.join("complete.record"), complete).unwrap();
        for partial in [b"{".as_slice(), b"#8\x1fpartial", b"{\"args\":[\"\xc3"] {
            std::fs::write(stub.log.join("pending"), partial).unwrap();
            let runs = stub.runs();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].pid, 7);
            assert_eq!(runs[0].args, ["completed"]);
        }
        std::fs::write(stub.log.join("pending"), b"#8\x1fpartial").unwrap();
        std::fs::rename(stub.log.join("pending"), stub.log.join("pending.record")).unwrap();
        assert!(stub.runs().iter().any(|run| run.args == ["partial"]));
    }

    #[test]
    #[should_panic]
    fn a_malformed_completed_record_still_fails() {
        let stub = stub_ssh(serde_json::json!({"exit": 0}));
        std::fs::write(stub.log.join("broken.record"), b"broken").unwrap();
        stub.runs();
    }
}
