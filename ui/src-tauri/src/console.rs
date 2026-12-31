//! Open `ariadne attach` in a terminal on this machine.
//!
//! The user can choose the terminal in Settings (`terminal.rs`). With no
//! choice, the OS picks it here. That pick is a pure
//! function of the OS, the environment, the default app for `.command` files
//! and a probe for each binary, so tests run it for every OS without starting
//! a terminal. No argument is ever
//! joined into a shell string.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cli::installed_cli;
use crate::terminal::{saved_choice, this_machine, Choice};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    pub(crate) fn current() -> Os {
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
    /// The directory to start in, when the program name alone has to resolve.
    pub(crate) cwd: Option<PathBuf>,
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
pub(crate) const MACOS_SCRIPT: [&str; 10] = [
    "on run argv",
    "set shellLine to \"\"",
    "repeat with argText in argv",
    "set shellLine to shellLine & (quoted form of (argText as text)) & \" \"",
    "end repeat",
    "tell application \"Terminal\"",
    "activate",
    "do script shellLine",
    "end tell",
    "end run",
];

pub(crate) const GHOSTTY: &str = "com.mitchellh.ghostty";

/// `MACOS_SCRIPT` for Ghostty: types the same quoted command into the user's
/// shell in a new window. Opening a `.command` file instead would make Ghostty
/// ask for a confirmation each time.
pub(crate) const GHOSTTY_SCRIPT: [&str; 12] = [
    "on run argv",
    "set shellLine to \"\"",
    "repeat with argText in argv",
    "set shellLine to shellLine & (quoted form of (argText as text)) & \" \"",
    "end repeat",
    "tell application id \"com.mitchellh.ghostty\"",
    "activate",
    "set surfaceConfig to new surface configuration",
    "set initial input of surfaceConfig to shellLine & linefeed",
    "new window with configuration surfaceConfig",
    "end tell",
    "end run",
];

/// The bundle id of the app macOS opens a `.command` file with, which is the
/// closest thing macOS has to a default terminal.
#[cfg(target_os = "macos")]
fn command_file_app() -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{ns_string, NSBundle};
    use objc2_uniform_type_identifiers::UTType;

    let kind = UTType::typeWithIdentifier(ns_string!("com.apple.terminal.shell-script"))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenContentType(&kind)?;
    let id = NSBundle::bundleWithURL(&app)?.bundleIdentifier()?;
    Some(id.to_string())
}

#[cfg(not(target_os = "macos"))]
fn command_file_app() -> Option<String> {
    None
}

const LINUX_TERMINALS: [(&str, &str); 6] = [
    ("x-terminal-emulator", "-e"),
    ("gnome-terminal", "--"),
    ("konsole", "-e"),
    ("kitty", ""),
    ("alacritty", "-e"),
    ("xterm", "-e"),
];

/// Refuse a value that a terminal or a shell could read as more than one word.
/// An id may also hold `~`: the session of a task on another host is
/// `far~TASK~SESSION`.
fn check_argument(label: &str, value: &str) -> Result<(), String> {
    let id = label == "id";
    if value.is_empty()
        || !value.bytes().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-') || (id && c == b'~')
        })
    {
        let allowed = if id {
            "'.', '_', '-' and '~'"
        } else {
            "'.', '_' and '-'"
        };
        return Err(format!(
            "The {label} is not valid. Use only letters, digits, {allowed}."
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

/// Choose the terminals to try. `env` reads an environment variable, `found`
/// tells whether a binary is on this machine, and `default_app` is the bundle
/// id of the app that opens `.command` files, on macOS only.
pub(crate) fn plan(
    os: Os,
    env: impl Fn(&str) -> Option<String>,
    found: impl Fn(&str) -> bool,
    default_app: Option<&str>,
    command: &[OsString],
) -> Plan {
    let mut candidates: Vec<Launch> = Vec::new();
    let launch = |name: &str, program: &str, args: Vec<OsString>, cwd: Option<PathBuf>| Launch {
        name: name.into(),
        program: program.into(),
        args,
        cwd,
    };
    let mut names_only: Vec<String> = Vec::new();
    match os {
        Os::Macos => {
            let mut scripts: Vec<(&str, &[&str])> = Vec::new();
            if default_app.is_some_and(|id| id.eq_ignore_ascii_case(GHOSTTY)) {
                scripts.push(("Ghostty", &GHOSTTY_SCRIPT));
            }
            scripts.push(("Terminal.app", &MACOS_SCRIPT));
            for (name, script) in scripts {
                let mut args: Vec<OsString> = Vec::new();
                for line in script {
                    args.push("-e".into());
                    args.push(line.into());
                }
                args.extend(command.iter().cloned());
                candidates.push(launch(name, "osascript", args, None));
            }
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
                candidates.push(launch(&name, &name, args, None));
            }
        }
        Os::Windows => {
            // `wt` reads an unescaped `;` as the end of a command, so escape it.
            let escaped = command
                .iter()
                .map(|arg| OsString::from(arg.to_string_lossy().replace(';', "\\;")))
                .collect();
            candidates.push(launch("wt", "wt", escaped, None));
            // `cmd` reads its own syntax in a path word, and Rust quotes a word only
            // for spaces. So start in the CLI's directory and name only the file,
            // when its name holds no such character. `id` and `host` hold none.
            // Split by hand on both separators, so the plan is the same on every OS.
            let cli = command[0].to_string_lossy().into_owned();
            // A root keeps its separator: `C:\ariadne` starts in `C:\`, never in `C:`,
            // the current directory of drive C.
            let split = cli.rfind(['\\', '/']).map(|at| {
                let dir = &cli[..at];
                let dir = if dir.is_empty() || dir.ends_with(':') {
                    &cli[..=at]
                } else {
                    dir
                };
                (dir, &cli[at + 1..])
            });
            match split {
                Some((dir, file))
                    if file
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-')) =>
                {
                    let mut args: Vec<OsString> = vec!["/c".into(), "start".into(), "".into()];
                    args.push(file.into());
                    args.extend(command[1..].iter().cloned());
                    candidates.push(launch(
                        "cmd /c start",
                        "cmd",
                        args,
                        Some(PathBuf::from(dir)),
                    ));
                }
                _ => names_only.push("cmd /c start".to_owned()),
            }
        }
    }
    let mut names: Vec<String> = candidates.iter().map(|l| l.name.clone()).collect();
    names.extend(names_only);
    let launches = candidates
        .into_iter()
        .filter(|l| found(&l.program))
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

/// Where a program of the user's own choice is: a full path, or a name on the
/// `PATH` or in the directories a desktop launcher leaves out of it.
pub(crate) fn find_program(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return (path.is_absolute() && path.is_file()).then(|| path.to_path_buf());
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|dirs| std::env::split_paths(&dirs).collect())
        .unwrap_or_default();
    if cfg!(unix) {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.into_iter().find_map(|dir| {
        let file = dir.join(program);
        if file.is_file() {
            return Some(file);
        }
        let exe = file.with_extension("exe");
        (cfg!(windows) && exe.is_file()).then_some(exe)
    })
}

fn no_terminal(names: &[String]) -> String {
    format!("No terminal started. Tried: {}.", names.join(", "))
}

/// How long a terminal may run before it counts as started. The command
/// returns at this point at the latest, and never waits for the terminal to close. A terminal that
/// cannot open a display, or an `osascript` that cannot reach Terminal, exits
/// with a failure inside this time.
const SETTLE: Duration = Duration::from_millis(300);

/// Start one terminal. It started when it is still running after `SETTLE` or
/// has exited with success.
fn launch(launch: &Launch) -> bool {
    let mut command = Command::new(&launch.program);
    command.args(&launch.args);
    if let Some(dir) = &launch.cwd {
        command.current_dir(dir);
    }
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if began.elapsed() < SETTLE => std::thread::sleep(Duration::from_millis(20)),
            _ => break,
        }
    }
    // Reap the process when it ends, so it never lingers as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

/// Start the first terminal that starts, and return without waiting for it
/// to close.
fn start(plan: Plan) -> Result<(), String> {
    if plan.launches.iter().any(launch) {
        Ok(())
    } else {
        Err(no_terminal(&plan.names))
    }
}

fn open(id: &str, host: Option<&str>, cli: PathBuf, choice: &Choice) -> Result<(), String> {
    let line = command_line(&cli, id, host);
    let os = Os::current();
    if let Some(chosen) = this_machine().chosen(os, choice, &line)? {
        return start(chosen);
    }
    start(plan(
        os,
        |name| std::env::var(name).ok(),
        on_path,
        command_file_app().as_deref(),
        &line,
    ))
}

#[tauri::command]
pub(crate) async fn open_console(
    app: tauri::AppHandle,
    id: String,
    host: Option<String>,
) -> Result<(), String> {
    check_argument("id", &id)?;
    if let Some(host) = &host {
        check_argument("host", host)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        open(&id, host.as_deref(), installed_cli()?, &saved_choice(&app)?)
    })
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
        let _: fn(tauri::AppHandle, String, Option<String>) -> _ = open_console;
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
        let error = check_argument("host", "far~box").unwrap_err();
        assert!(error.contains("host") && !error.contains('~'), "{error}");
    }

    #[test]
    fn accepts_the_session_id_of_a_task_on_another_host() {
        let far = "far~01mb4q9zdmra71vqreqctmtwre~01mb4qbhhd7f79jgcv4cf4gc8k";
        assert_eq!(check_argument("id", far), Ok(()));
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
        let tricky = command_line(Path::new("/o p/ariadne"), "a.b", Some("$h"));
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            let plan = plan(os, no_env, all, None, &tricky);
            assert!(!plan.launches.is_empty());
            for launch in plan.launches {
                // cmd starts in the CLI's directory and names the file alone.
                let program = if launch.cwd.is_some() {
                    assert_eq!(launch.cwd, Some(PathBuf::from("/o p")));
                    "ariadne"
                } else {
                    "/o p/ariadne"
                };
                assert_eq!(tail(&launch, 5), [program, "attach", "a.b", "--host", "$h"]);
            }
        }
    }

    #[test]
    fn macos_runs_terminal_app_through_osascript() {
        let plan = plan(Os::Macos, no_env, all, None, &line(None));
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
    fn macos_tries_ghostty_first_when_it_opens_command_files() {
        let tricky = command_line(Path::new("/o p/ariadne"), "a.b", Some("$h"));
        let plan = plan(
            Os::Macos,
            no_env,
            all,
            Some("com.mitchellh.Ghostty"),
            &tricky,
        );
        assert_eq!(plan.names, ["Ghostty", "Terminal.app"]);
        let ghostty = &plan.launches[0];
        assert_eq!(ghostty.program, "osascript");
        assert!(ghostty
            .args
            .contains(&format!("tell application id \"{GHOSTTY}\"").into()));
        assert_eq!(
            tail(ghostty, 5),
            ["/o p/ariadne", "attach", "a.b", "--host", "$h"]
        );
    }

    #[test]
    fn macos_keeps_terminal_app_when_another_app_opens_command_files() {
        for app in ["com.apple.Terminal", "dev.zed.Zed"] {
            let plan = plan(Os::Macos, no_env, all, Some(app), &line(None));
            assert_eq!(plan.names, ["Terminal.app"], "{app}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_reads_the_app_that_opens_command_files() {
        // Every macOS has Terminal.app, so some app always opens them.
        assert!(command_file_app().is_some_and(|id| id.contains('.')));
    }

    #[test]
    fn linux_tries_terminal_variable_then_the_fixed_list_in_order() {
        let env = |name: &str| (name == "TERMINAL").then(|| "foot".to_owned());
        let plan = plan(Os::Linux, env, all, None, &line(None));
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
        let plan = plan(Os::Linux, no_env, found, None, &line(None));
        let programs: Vec<_> = plan.launches.iter().map(|l| l.program.as_str()).collect();
        assert_eq!(programs, ["konsole", "xterm"]);
        assert_eq!(plan.names.len(), 6);
    }

    #[test]
    fn windows_tries_wt_then_cmd_start() {
        let plan = plan(Os::Windows, no_env, all, None, &line(None));
        assert_eq!(plan.names, ["wt", "cmd /c start"]);
        assert_eq!(plan.launches[0].program, "wt");
        assert_eq!(plan.launches[1].program, "cmd");
        assert_eq!(plan.launches[1].args[..3], ["/c", "start", ""]);
    }

    #[test]
    fn names_every_terminal_it_tried_when_none_starts() {
        let plan = plan(Os::Linux, no_env, |_| false, None, &line(None));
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
                cwd: None,
            }],
            names: vec!["sleep".into()],
        };
        let began = std::time::Instant::now();
        if on_path("sleep") {
            assert!(start(plan).is_ok());
            assert!(began.elapsed().as_secs() < 2);
        }
    }

    #[test]
    fn grants_no_shell_plugin_and_no_new_permission() {
        let capabilities = include_str!("../capabilities/default.json");
        assert!(!capabilities.contains("shell"));
        assert!(!capabilities.contains("open_console"));
        assert!(!capabilities.contains("terminal"));
        let manifest = include_str!("../Cargo.toml");
        assert!(!manifest.contains("tauri-plugin-shell"));
    }

    #[test]
    fn windows_runs_a_path_with_cmd_syntax_or_a_semicolon_without_a_shell_string() {
        for dir in [
            "C:\\Program Files\\Ariadne",
            "C:\\a;b",
            "C:\\a&b",
            "C:\\a%PATH%",
            "C:\\a^b",
        ] {
            let cli = format!("{dir}\\ariadne");
            let plan = plan_for(Os::Windows, &cli);
            assert_eq!(plan.launches.len(), 2, "{dir}");
            // wt gets the whole path as one argument, with `;` escaped.
            let wt = &plan.launches[0];
            assert_eq!(wt.program, "wt");
            assert_eq!(wt.args, [cli.replace(';', "\\;").as_str(), "attach", "x"]);
            // cmd starts in the CLI's directory and names only the file.
            let cmd = &plan.launches[1];
            assert_eq!(cmd.program, "cmd");
            assert_eq!(cmd.args, ["/c", "start", "", "ariadne", "attach", "x"]);
            assert_eq!(cmd.cwd, Some(PathBuf::from(dir)));
        }
    }

    fn plan_for(os: Os, cli: &str) -> Plan {
        plan(
            os,
            no_env,
            all,
            None,
            &command_line(Path::new(cli), "x", None),
        )
    }

    #[cfg(unix)]
    fn script(dir: &Path, name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ariadne-console-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn a_launched_terminal_receives_each_argument_whole() {
        let dir = scratch("args");
        let out = dir.join("argv");
        let term = script(
            &dir,
            "term",
            &format!(
                "for a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'",
                out.display()
            ),
        );
        let cli = dir.join("a b&c;$(x)").join("ariadne");
        let line = command_line(&cli, "i.d", Some("h-1"));
        let mut args = vec!["-e".into()];
        args.extend(line);
        let plan = Plan {
            launches: vec![Launch {
                name: "t".into(),
                program: "sh".into(),
                args: [vec![term.into()], args].concat(),
                cwd: None,
            }],
            names: vec!["t".into()],
        };
        start(plan).unwrap();
        let got = std::fs::read_to_string(&out).unwrap();
        let want = format!("-e\n{}\nattach\ni.d\n--host\nh-1\n", cli.display());
        assert_eq!(got, want);
    }

    #[cfg(unix)]
    #[test]
    fn a_terminal_that_starts_but_fails_hands_over_to_the_next() {
        let dir = scratch("next");
        let marker = dir.join("ran");
        let bad = script(&dir, "bad", "exit 1");
        let good = script(&dir, "good", &format!("touch '{}'", marker.display()));
        let launch = |name: &str, program: String| Launch {
            name: name.into(),
            program: "sh".into(),
            args: vec![program.into()],
            cwd: None,
        };
        let plan = Plan {
            launches: vec![launch("bad", bad), launch("good", good)],
            names: vec!["bad".into(), "good".into()],
        };
        start(plan).unwrap();
        assert!(marker.exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_osascript_that_fails_returns_an_error_naming_terminal_app() {
        let dir = scratch("osa");
        let bad = script(&dir, "osascript", "exit 1");
        let plan = Plan {
            launches: vec![Launch {
                name: "Terminal.app".into(),
                program: "sh".into(),
                args: vec![bad.into()],
                cwd: None,
            }],
            names: vec!["Terminal.app".into()],
        };
        let error = start(plan).unwrap_err();
        assert!(error.contains("Terminal.app"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_starts_in_its_directory() {
        let dir = scratch("cwd");
        let out = dir.join("pwd");
        let term = script(&dir, "term", &format!("pwd > '{}'", out.display()));
        let plan = Plan {
            launches: vec![Launch {
                name: "t".into(),
                program: "sh".into(),
                args: vec![term.into()],
                cwd: Some(dir.clone()),
            }],
            names: vec!["t".into()],
        };
        start(plan).unwrap();
        let got = std::fs::read_to_string(&out).unwrap();
        assert_eq!(
            Path::new(got.trim()).canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
    }

    #[test]
    fn windows_cmd_in_a_root_directory_keeps_the_root() {
        for (cli, dir) in [
            ("C:\\ariadne", "C:\\"),
            ("/ariadne", "/"),
            ("C:/ariadne", "C:/"),
        ] {
            let plan = plan_for(Os::Windows, cli);
            let cmd = plan.launches.iter().find(|l| l.program == "cmd").unwrap();
            assert_eq!(cmd.cwd, Some(PathBuf::from(dir)), "{cli}");
            assert_eq!(cmd.args, ["/c", "start", "", "ariadne", "attach", "x"]);
        }
    }

    #[test]
    fn the_macos_script_names_its_variables_with_no_applescript_class_or_command() {
        // `word` is a text class and `command` a modifier key; neither compiles as a variable.
        let script = [MACOS_SCRIPT.join("\n"), GHOSTTY_SCRIPT.join("\n")].join("\n");
        for reserved in ["word", "command"] {
            assert!(
                !script
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == reserved),
                "{reserved}"
            );
        }
        assert!(script.contains("repeat with argText in argv"));
        assert!(script.contains("do script shellLine"));
    }
}
