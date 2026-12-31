//! A real `ariadned` process, for the tests about what only the binary
//! does: its signals, its listeners and the files it leaves in its home.

use std::ffi::OsStr;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

/// Turns off the daemon's daily fetch of the model prices (model-prices).
const PRICE_FETCH: &str = "ARIADNE_PRICE_FETCH";

/// The command of `binary`, an `ariadned` that a test starts itself. Its
/// daemon fetches nothing from models.dev, whatever the shell that runs the
/// tests says. Its `HOME` is `user_home`: a daemon links its skills into the
/// native folders there, and no test daemon may touch the real ones.
pub(crate) fn command(binary: impl AsRef<OsStr>, user_home: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(binary);
    command.env(PRICE_FETCH, "off").env("HOME", user_home);
    command
}

/// Runs `ariadned` under a python3 parent that kills it if the test process
/// dies, so no daemon outlives the test however that ends.
const WRAPPER: &str = "import os, subprocess, sys, time
parent = os.getppid()
child = subprocess.Popen(sys.argv[1:])
while child.poll() is None:
    if os.getppid() != parent:
        child.kill()
        break
    # Stand-in poll: the pace of the parent check.
    time.sleep(0.2)
";

/// A running `ariadned`. Dropping it kills it, the wrapper with it.
pub(crate) struct Daemon {
    wrapper: std::process::Child,
    /// All that it wrote, for the report of a test that fails.
    output: std::fs::File,
    /// The daemon's `HOME`, where it links its skills.
    pub(crate) user_home: tempfile::TempDir,
    pub(crate) pid_file: PathBuf,
}

impl Daemon {
    /// Start `ariadned` on `home`, with `env` beside the narrow `PATH`. Like
    /// [`command`], it fetches no model prices and has a `HOME` of its own.
    pub(crate) fn spawn(home: &Path, env: &[(&str, &str)]) -> Self {
        let user_home = tempfile::tempdir().unwrap();
        let python = command("python3", user_home.path());
        Self::start(python, user_home, home, env)
    }

    /// The same daemon with the price fetch a user has: the variable unset.
    /// Only a test that gives it a proxy of its own starts one.
    pub(crate) fn spawn_fetching(home: &Path, env: &[(&str, &str)]) -> Self {
        let user_home = tempfile::tempdir().unwrap();
        let mut python = std::process::Command::new("python3");
        python.env_remove(PRICE_FETCH).env("HOME", user_home.path());
        Self::start(python, user_home, home, env)
    }

    fn start(
        mut python: std::process::Command,
        user_home: tempfile::TempDir,
        home: &Path,
        env: &[(&str, &str)],
    ) -> Self {
        let output = tempfile::tempfile().unwrap();
        Self {
            wrapper: python
                .args(["-c", WRAPPER, env!("CARGO_BIN_EXE_ariadned"), "--home"])
                .arg(home)
                // The test starts no agent. Keep the daemon from probing any
                // coding-agent command the machine happens to have installed;
                // it still has the system `git` and the stub `gh` by absolute
                // path through the home configuration.
                .env("PATH", "/usr/bin:/bin")
                .envs(env.iter().copied())
                .stdout(output.try_clone().unwrap())
                .stderr(output.try_clone().unwrap())
                .spawn()
                .unwrap(),
            output,
            user_home,
            pid_file: ariadne_client::endpoint::pid_file(home),
        }
    }

    pub(crate) fn pid(&self) -> Option<String> {
        std::fs::read_to_string(&self.pid_file)
            .ok()
            .map(|pid| pid.trim().to_string())
    }

    pub(crate) fn signal(&self, signal: &str) -> bool {
        self.pid().is_some_and(|pid| {
            std::process::Command::new("kill")
                .args([signal, &pid])
                .status()
                .unwrap()
                .success()
        })
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.signal("-KILL");
        let _ = self.wrapper.kill();
        let _ = self.wrapper.wait();
        // A daemon that never answered says why nowhere else.
        if std::thread::panicking() {
            let mut output = String::new();
            let _ = self.output.rewind();
            let _ = self.output.read_to_string(&mut output);
            eprintln!("ariadned wrote:\n{output}");
        }
    }
}
