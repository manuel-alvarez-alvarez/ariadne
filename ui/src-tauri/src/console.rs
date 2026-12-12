//! Open `ariadne attach` in a terminal on this machine.
//!
//! The terminal is chosen by the OS, with no setting. The choice is a pure
//! function of the OS, the environment and a probe for each binary, so tests
//! run it for every OS without starting a terminal. No argument is ever
//! joined into a shell string.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::cli::installed_cli;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// One process to start: a program and its arguments, one per element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    /// The terminal's name, as the error message shows it.
    pub(crate) name: String,
    pub(crate) program: String,
    pub(crate) args: Vec<OsString>,
}

/// The terminals to try, in order, and the names of every terminal the OS
/// would try, found or not.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) launches: Vec<Launch>,
    pub(crate) names: Vec<String>,
}

/// AppleScript that runs its arguments as one quoted command in Terminal.app.
/// The arguments reach it as `argv`, never inside the script text.
const MACOS_SCRIPT: [&str; 10] = [
    "on run argv",
    "set command to \"\"",
    "repeat with word in argv",
    "set command to command & (quoted form of (word as text)) & \" \"",
    "end repeat",
    "tell application \"Terminal\"",
    "activate",
    "do script command",
    "end tell",
    "end run",
];

const LINUX_TERMINALS: [(&str, &str); 6] = [
    ("x-terminal-emulator", "-e"),
    ("gnome-terminal", "--"),
    ("konsole", "-e"),
    ("kitty", ""),
    ("alacritty", "-e"),
    ("xterm", "-e"),
];

fn check_argument(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    {
        return Err(format!(
            "The {label} is not valid. Use only letters, digits, '.', '_' and '-'."
        ));
    }
    Ok(())
}

/// The command line `<cli> attach <id> [--host <host>]`.
fn command_line(cli: &Path, id: &str, host: Option<&str>) -> Vec<OsString> {
    let mut line = vec![cli.into(), "attach".into(), id.into()];
    if let Some(host) = host {
        line.push("--host".into());
        line.push(host.into());
    }
    line
}

/// Choose the terminals to try. `env` reads an environment variable and
/// `found` tells whether a binary is on this machine.
pub(crate) fn plan(
    os: Os,
    env: impl Fn(&str) -> Option<String>,
    found: impl Fn(&str) -> bool,
    command: &[OsString],
) -> Plan {
    let mut candidates: Vec<(String, String, Vec<OsString>)> = Vec::new();
    match os {
        Os::Macos => {
            let mut args: Vec<OsString> = Vec::new();
            for line in MACOS_SCRIPT {
                args.push("-e".into());
                args.push(line.into());
            }
            args.extend(command.iter().cloned());
            candidates.push(("Terminal.app".into(), "osascript".into(), args));
        }
        Os::Linux => {
            let mut terminals: Vec<(String, &str)> = Vec::new();
            if let Some(terminal) = env("TERMINAL").filter(|name| !name.trim().is_empty()) {
                terminals.push((terminal, "-e"));
            }
            terminals.extend(LINUX_TERMINALS.map(|(name, flag)| (name.to_owned(), flag)));
            for (name, flag) in terminals {
                let mut args: Vec<OsString> = Vec::new();
                if !flag.is_empty() {
                    args.push(flag.into());
                }
                args.extend(command.iter().cloned());
                candidates.push((name.clone(), name, args));
            }
        }
        Os::Windows => {
            candidates.push(("wt".into(), "wt".into(), command.to_vec()));
            let mut args: Vec<OsString> = vec!["/c".into(), "start".into(), "".into()];
            args.extend(command.iter().cloned());
            candidates.push(("cmd /c start".into(), "cmd".into(), args));
        }
    }
    let names = candidates.iter().map(|(name, ..)| name.clone()).collect();
    let launches = candidates
        .into_iter()
        .filter(|(_, program, _)| found(program))
        .map(|(name, program, args)| Launch {
            name,
            program,
            args,
        })
        .collect();
    Plan { launches, names }
}

fn on_path(program: &str) -> bool {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return path.is_file();
    }
    let Some(dirs) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&dirs).any(|dir| {
        let file = dir.join(program);
        file.is_file() || (cfg!(windows) && file.with_extension("exe").is_file())
    })
}

fn no_terminal(names: &[String]) -> String {
    format!("No terminal started. Tried: {}.", names.join(", "))
}

/// Start the first terminal that starts, and return without waiting for it.
fn start(plan: Plan) -> Result<(), String> {
    for launch in plan.launches {
        let spawned = Command::new(&launch.program)
            .args(&launch.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = spawned {
            // Reap the process when it ends, so it never lingers as a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
    }
    Err(no_terminal(&plan.names))
}

fn open(id: &str, host: Option<&str>, cli: PathBuf) -> Result<(), String> {
    let line = command_line(&cli, id, host);
    start(plan(
        Os::current(),
        |name| std::env::var(name).ok(),
        on_path,
        &line,
    ))
}

#[tauri::command]
pub(crate) async fn open_console(id: String, host: Option<String>) -> Result<(), String> {
    check_argument("id", &id)?;
    if let Some(host) = &host {
        check_argument("host", host)?;
    }
    tauri::async_runtime::spawn_blocking(move || open(&id, host.as_deref(), installed_cli()?))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli() -> PathBuf {
        PathBuf::from("/opt/ariadne/ariadne")
    }

    fn line(host: Option<&str>) -> Vec<OsString> {
        command_line(&cli(), "abc-1", host)
    }

    fn tail(launch: &Launch, count: usize) -> Vec<String> {
        launch.args[launch.args.len() - count..]
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn all(_: &str) -> bool {
        true
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn registers_open_console_with_id_and_host() {
        let source = include_str!("lib.rs");
        assert!(source.contains("console::open_console"));
        let _: fn(String, Option<String>) -> _ = open_console;
    }

    #[test]
    fn refuses_an_id_or_host_outside_the_allowed_characters() {
        for bad in ["a b", "a;b", "a/b", "a$b", "é", "a\nb", "", "a`b", "a'b"] {
            let error = check_argument("id", bad).unwrap_err();
            assert!(error.contains("id"), "{error}");
            let error = check_argument("host", bad).unwrap_err();
            assert!(error.contains("host"), "{error}");
        }
        for good in ["Abc-1.x_9", "01HZ"] {
            assert!(check_argument("id", good).is_ok());
        }
    }

    #[test]
    fn builds_attach_with_the_host_only_when_set() {
        let local = line(None);
        assert_eq!(local, ["/opt/ariadne/ariadne", "attach", "abc-1"]);
        let remote = line(Some("box.1"));
        assert_eq!(
            remote,
            ["/opt/ariadne/ariadne", "attach", "abc-1", "--host", "box.1"]
        );
    }

    #[test]
    fn keeps_each_argument_whole_on_every_os() {
        // A name that would split or expand in a shell stays one argument.
        let tricky = command_line(Path::new("/o p/ariadne"), "a;b", Some("$h"));
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            let plan = plan(os, no_env, all, &tricky);
            assert!(!plan.launches.is_empty());
            for launch in plan.launches {
                assert_eq!(
                    tail(&launch, 5),
                    ["/o p/ariadne", "attach", "a;b", "--host", "$h"]
                );
            }
        }
    }

    #[test]
    fn macos_runs_terminal_app_through_osascript() {
        let plan = plan(Os::Macos, no_env, all, &line(None));
        assert_eq!(plan.names, ["Terminal.app"]);
        assert_eq!(plan.launches[0].program, "osascript");
        let script: Vec<_> = plan.launches[0]
            .args
            .iter()
            .map(|a| a.to_string_lossy())
            .collect();
        assert!(script
            .iter()
            .any(|a| a.contains("tell application \"Terminal\"")));
        assert!(!script
            .iter()
            .any(|a| a.contains("abc-1") && a.contains("tell")));
    }

    #[test]
    fn linux_tries_terminal_variable_then_the_fixed_list_in_order() {
        let env = |name: &str| (name == "TERMINAL").then(|| "foot".to_owned());
        let plan = plan(Os::Linux, env, all, &line(None));
        assert_eq!(
            plan.names,
            [
                "foot",
                "x-terminal-emulator",
                "gnome-terminal",
                "konsole",
                "kitty",
                "alacritty",
                "xterm"
            ]
        );
        let programs: Vec<_> = plan.launches.iter().map(|l| l.program.as_str()).collect();
        assert_eq!(programs, plan.names);
    }

    #[test]
    fn linux_skips_a_terminal_that_is_not_installed() {
        let found = |name: &str| matches!(name, "konsole" | "xterm");
        let plan = plan(Os::Linux, no_env, found, &line(None));
        let programs: Vec<_> = plan.launches.iter().map(|l| l.program.as_str()).collect();
        assert_eq!(programs, ["konsole", "xterm"]);
        assert_eq!(plan.names.len(), 6);
    }

    #[test]
    fn windows_tries_wt_then_cmd_start() {
        let plan = plan(Os::Windows, no_env, all, &line(None));
        assert_eq!(plan.names, ["wt", "cmd /c start"]);
        assert_eq!(plan.launches[0].program, "wt");
        assert_eq!(plan.launches[1].program, "cmd");
        assert_eq!(plan.launches[1].args[..2], ["/c", "start"]);
    }

    #[test]
    fn names_every_terminal_it_tried_when_none_starts() {
        let plan = plan(Os::Linux, no_env, |_| false, &line(None));
        assert!(plan.launches.is_empty());
        let error = start(plan).unwrap_err();
        for name in [
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "kitty",
            "alacritty",
            "xterm",
        ] {
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn returns_when_the_terminal_starts_without_waiting_for_it() {
        let plan = Plan {
            launches: vec![Launch {
                name: "sleep".into(),
                program: "sleep".into(),
                args: vec!["5".into()],
            }],
            names: vec!["sleep".into()],
        };
        let began = std::time::Instant::now();
        if on_path("sleep") {
            assert!(start(plan).is_ok());
            assert!(began.elapsed().as_secs() < 3);
        }
    }

    #[test]
    fn grants_no_shell_plugin_and_no_new_permission() {
        let capabilities = include_str!("../capabilities/default.json");
        assert!(!capabilities.contains("shell"));
        assert!(!capabilities.contains("open_console"));
        let manifest = include_str!("../Cargo.toml");
        assert!(!manifest.contains("tauri-plugin-shell"));
    }
}
