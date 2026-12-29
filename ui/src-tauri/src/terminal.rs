//! Which terminal "Open console" starts, as the settings dialog sets it.
//!
//! The choice is a file of this machine's desktop app, not the daemon's: the
//! terminal opens here even for an agent on another host. The webview reads
//! and writes it only through the two commands below, which validate it, and
//! `open_console` never takes a program from its caller.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::console::{find_program, plan, Launch, Os, Plan, GHOSTTY, GHOSTTY_SCRIPT, MACOS_SCRIPT};

/// The word of a custom command that stands for `ariadne attach <id>`.
const PLACEHOLDER: &str = "{command}";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Choice {
    /// The OS picks, as `console::plan` says.
    #[default]
    Automatic,
    Known {
        id: String,
    },
    Custom {
        command: String,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TerminalOption {
    id: String,
    name: String,
    installed: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct TerminalSettings {
    choice: Choice,
    /// The known terminals on this machine, and the chosen one even when it
    /// is no longer there.
    options: Vec<TerminalOption>,
    /// Why the saved choice could not be read.
    error: Option<String>,
}

/// How a known terminal is started.
enum Start {
    /// AppleScript to the app with this bundle id.
    Script(&'static str, &'static [&'static str]),
    /// A binary inside the app with this bundle id, and its leading arguments.
    App(&'static str, &'static str, &'static [&'static str]),
    /// A program on the `PATH`, and its leading arguments.
    Program(&'static str, &'static [&'static str]),
    /// The launch of this name in the automatic plan, which escapes for it.
    Planned(&'static str, &'static str),
}

struct Known {
    id: &'static str,
    name: &'static str,
    start: Start,
}

const fn known(id: &'static str, name: &'static str, start: Start) -> Known {
    Known { id, name, start }
}

/// `MACOS_SCRIPT` for iTerm2.
const ITERM_SCRIPT: [&str; 13] = [
    "on run argv",
    "set shellLine to \"\"",
    "repeat with argText in argv",
    "set shellLine to shellLine & (quoted form of (argText as text)) & \" \"",
    "end repeat",
    "tell application id \"com.googlecode.iterm2\"",
    "activate",
    "set newWindow to (create window with default profile)",
    "tell current session of newWindow",
    "write text shellLine",
    "end tell",
    "end tell",
    "end run",
];

const MACOS: [Known; 6] = [
    known(
        "terminal",
        "Terminal.app",
        Start::Script("com.apple.Terminal", &MACOS_SCRIPT),
    ),
    known(
        "ghostty",
        "Ghostty",
        Start::Script(GHOSTTY, &GHOSTTY_SCRIPT),
    ),
    known(
        "iterm2",
        "iTerm2",
        Start::Script("com.googlecode.iterm2", &ITERM_SCRIPT),
    ),
    known(
        "kitty",
        "kitty",
        Start::App("net.kovidgoyal.kitty", "kitty", &[]),
    ),
    known(
        "alacritty",
        "Alacritty",
        Start::App("org.alacritty", "alacritty", &["-e"]),
    ),
    known(
        "wezterm",
        "WezTerm",
        Start::App("com.github.wez.wezterm", "wezterm", &["start", "--"]),
    ),
];

const LINUX: [Known; 7] = [
    known("ghostty", "Ghostty", Start::Program("ghostty", &["-e"])),
    known(
        "gnome-terminal",
        "GNOME Terminal",
        Start::Program("gnome-terminal", &["--"]),
    ),
    known("konsole", "Konsole", Start::Program("konsole", &["-e"])),
    known("kitty", "kitty", Start::Program("kitty", &[])),
    known(
        "alacritty",
        "Alacritty",
        Start::Program("alacritty", &["-e"]),
    ),
    known(
        "wezterm",
        "WezTerm",
        Start::Program("wezterm", &["start", "--"]),
    ),
    known("xterm", "xterm", Start::Program("xterm", &["-e"])),
];

const WINDOWS: [Known; 4] = [
    known("wt", "Windows Terminal", Start::Planned("wt", "wt")),
    known(
        "cmd",
        "Command Prompt",
        Start::Planned("cmd /c start", "cmd"),
    ),
    known(
        "alacritty",
        "Alacritty",
        Start::Program("alacritty", &["-e"]),
    ),
    known(
        "wezterm",
        "WezTerm",
        Start::Program("wezterm", &["start", "--"]),
    ),
];

fn terminals(os: Os) -> &'static [Known] {
    match os {
        Os::Macos => &MACOS,
        Os::Linux => &LINUX,
        Os::Windows => &WINDOWS,
    }
}

/// Where this machine keeps things: a program by name, a macOS app by bundle id.
pub(crate) struct Machine<P, A> {
    pub(crate) program: P,
    pub(crate) app: A,
}

impl<P, A> Machine<P, A>
where
    P: Fn(&str) -> Option<PathBuf>,
    A: Fn(&str) -> Option<PathBuf>,
{
    /// The program to start for a known terminal, `None` when it is not installed.
    fn locate(&self, terminal: &Known) -> Option<PathBuf> {
        match terminal.start {
            Start::Script(bundle, _) => (self.app)(bundle).map(|_| "osascript".into()),
            Start::App(bundle, binary, _) => {
                (self.app)(bundle).map(|app| app.join("Contents/MacOS").join(binary))
            }
            Start::Program(program, _) | Start::Planned(_, program) => (self.program)(program),
        }
    }

    fn options(&self, os: Os, choice: &Choice) -> Vec<TerminalOption> {
        terminals(os)
            .iter()
            .map(|terminal| TerminalOption {
                id: terminal.id.into(),
                name: terminal.name.into(),
                installed: self.locate(terminal).is_some(),
            })
            .filter(|option| {
                option.installed || matches!(choice, Choice::Known { id } if *id == option.id)
            })
            .collect()
    }

    /// The one launch of a terminal the user picked. Nothing follows it: a
    /// picked terminal that does not start is an error, not another terminal.
    pub(crate) fn chosen(
        &self,
        os: Os,
        choice: &Choice,
        command: &[OsString],
    ) -> Result<Option<Plan>, String> {
        let launch = match choice {
            Choice::Automatic => return Ok(None),
            Choice::Known { id } => {
                let terminal = find_known(os, id)?;
                let program = self.locate(terminal).ok_or_else(|| {
                    format!(
                        "{} is not installed. Choose another terminal in Settings.",
                        terminal.name
                    )
                })?;
                known_launch(os, terminal, &program, command)?
            }
            Choice::Custom { command: template } => {
                let mut words = parse_custom(os, template)?.into_iter();
                let name = words.next().unwrap_or_default();
                let program = (self.program)(&name).ok_or_else(|| {
                    format!("Cannot find {name}. Change the terminal command in Settings.")
                })?;
                let mut args = Vec::new();
                for word in words {
                    if word == PLACEHOLDER {
                        args.extend(command.iter().cloned());
                    } else {
                        args.push(word.into());
                    }
                }
                Launch {
                    name,
                    program: program.to_string_lossy().into_owned(),
                    args,
                    cwd: None,
                }
            }
        };
        Ok(Some(Plan {
            names: vec![launch.name.clone()],
            launches: vec![launch],
        }))
    }
}

fn find_known(os: Os, id: &str) -> Result<&'static Known, String> {
    terminals(os)
        .iter()
        .find(|terminal| terminal.id == id)
        .ok_or_else(|| "Unknown terminal. Choose another one in Settings.".into())
}

fn known_launch(
    os: Os,
    terminal: &Known,
    program: &Path,
    command: &[OsString],
) -> Result<Launch, String> {
    let mut args: Vec<OsString> = Vec::new();
    match terminal.start {
        Start::Script(_, script) => {
            for line in script {
                args.push("-e".into());
                args.push(line.into());
            }
        }
        Start::App(_, _, flags) | Start::Program(_, flags) => {
            args.extend(flags.iter().map(OsString::from));
        }
        Start::Planned(name, _) => {
            return plan(os, |_| None, |_| true, None, command)
                .launches
                .into_iter()
                .find(|launch| launch.name == name)
                .ok_or_else(|| format!("{} cannot run this Ariadne path.", terminal.name));
        }
    }
    args.extend(command.iter().cloned());
    Ok(Launch {
        name: terminal.name.into(),
        program: program.to_string_lossy().into_owned(),
        args,
        cwd: None,
    })
}

/// Split a custom command into words. Quotes group a word, and a backslash
/// escapes the next character except on Windows, where it separates a path.
/// Nothing else is special: no shell ever reads the line.
fn split_words(os: Os, line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_with(String::new);
            }
            (None | Some('"'), '\\') if os != Os::Windows => {
                let next = chars.next().ok_or("The command ends with a backslash.")?;
                word.get_or_insert_with(String::new).push(next);
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (_, c) => word.get_or_insert_with(String::new).push(c),
        }
    }
    if quote.is_some() {
        return Err("The command has a quote that is not closed.".into());
    }
    words.extend(word);
    Ok(words)
}

/// The words of a custom command: a program, then arguments of which exactly
/// one is the placeholder.
fn parse_custom(os: Os, line: &str) -> Result<Vec<String>, String> {
    let words = split_words(os, line)?;
    match words.first() {
        None => return Err("Enter a terminal command.".into()),
        Some(program) if program.is_empty() || program.contains(PLACEHOLDER) => {
            return Err(format!(
                "Start the command with a terminal program, before {PLACEHOLDER}."
            ));
        }
        Some(program) => {
            let path = Path::new(program);
            if path.components().count() > 1 && !path.is_absolute() {
                return Err("Use the program's name or its full path.".into());
            }
        }
    }
    let whole = words.iter().filter(|word| *word == PLACEHOLDER).count();
    if whole != 1 || line.matches(PLACEHOLDER).count() != 1 {
        return Err(format!(
            "Put {PLACEHOLDER} in the command once, as an argument of its own."
        ));
    }
    Ok(words)
}

fn validate(os: Os, choice: &Choice) -> Result<(), String> {
    match choice {
        Choice::Automatic => Ok(()),
        Choice::Known { id } => find_known(os, id).map(|_| ()),
        Choice::Custom { command } => parse_custom(os, command).map(|_| ()),
    }
}

/// The saved choice, held to the same rules as a new one: the file can be
/// edited by hand or copied from another OS.
fn read(os: Os, path: &Path) -> Result<Choice, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Choice::Automatic);
        }
        Err(error) => return Err(format!("Cannot read the terminal setting. {error}")),
    };
    serde_json::from_str(&text)
        .ok()
        .filter(|choice| validate(os, choice).is_ok())
        .ok_or_else(|| {
            "The saved terminal setting is not valid. Choose a terminal in Settings.".into()
        })
}

/// Write beside the file and rename, so a crash never leaves half a setting.
fn write(path: &Path, choice: &Choice) -> Result<(), String> {
    let save = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let next = path.with_extension("json.new");
        std::fs::write(&next, serde_json::to_vec_pretty(choice)?)?;
        std::fs::rename(&next, path)
    };
    save().map_err(|error| format!("Cannot save the terminal setting. {error}"))
}

fn setting_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("terminal.json"))
        .map_err(|error| error.to_string())
}

pub(crate) fn saved_choice(app: &AppHandle) -> Result<Choice, String> {
    read(Os::current(), &setting_path(app)?)
}

/// Where macOS has the app with this bundle id.
#[cfg(target_os = "macos")]
fn app_path(bundle: &str) -> Option<PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?
        .path()
        .map(|path| PathBuf::from(path.to_string()))
}

#[cfg(not(target_os = "macos"))]
fn app_path(_: &str) -> Option<PathBuf> {
    None
}

type Find = fn(&str) -> Option<PathBuf>;

pub(crate) fn this_machine() -> Machine<Find, Find> {
    Machine {
        program: find_program,
        app: app_path,
    }
}

fn settings(saved: Result<Choice, String>) -> TerminalSettings {
    let (choice, error) = match saved {
        Ok(choice) => (choice, None),
        Err(error) => (Choice::Automatic, Some(error)),
    };
    TerminalSettings {
        options: this_machine().options(Os::current(), &choice),
        choice,
        error,
    }
}

#[tauri::command]
pub(crate) async fn terminal_settings(app: AppHandle) -> Result<TerminalSettings, String> {
    tauri::async_runtime::spawn_blocking(move || settings(saved_choice(&app)))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn set_terminal(
    app: AppHandle,
    choice: Choice,
) -> Result<TerminalSettings, String> {
    tauri::async_runtime::spawn_blocking(move || {
        validate(Os::current(), &choice)?;
        write(&setting_path(&app)?, &choice)?;
        Ok(settings(Ok(choice)))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Os; 3] = [Os::Macos, Os::Linux, Os::Windows];

    fn command() -> Vec<OsString> {
        ["/o p/ariadne", "attach", "a.b", "--host", "$h"]
            .map(OsString::from)
            .to_vec()
    }

    fn everything() -> Machine<Find, Find> {
        Machine {
            program: |name| Some(Path::new("/bin").join(name)),
            app: |bundle| Some(Path::new("/Applications").join(bundle)),
        }
    }

    fn nothing() -> Machine<Find, Find> {
        Machine {
            program: |_| None,
            app: |_| None,
        }
    }

    fn pick(id: &str) -> Choice {
        Choice::Known { id: id.into() }
    }

    fn custom(command: &str) -> Choice {
        Choice::Custom {
            command: command.into(),
        }
    }

    fn only_launch(os: Os, choice: &Choice) -> Launch {
        let mut plan = everything()
            .chosen(os, choice, &command())
            .unwrap()
            .unwrap();
        assert_eq!(plan.launches.len(), 1);
        plan.launches.remove(0)
    }

    #[test]
    fn automatic_leaves_the_choice_to_the_os() {
        for os in ALL {
            let plan = everything().chosen(os, &Choice::Automatic, &command());
            assert_eq!(plan, Ok(None));
        }
    }

    #[test]
    fn every_known_terminal_gets_the_command_as_whole_arguments() {
        for os in ALL {
            for terminal in terminals(os) {
                let launch = only_launch(os, &pick(terminal.id));
                let args = &launch.args[launch.args.len() - 4..];
                assert_eq!(args, &command()[1..], "{}", terminal.id);
            }
        }
    }

    #[test]
    fn known_terminals_start_the_way_each_one_takes_a_command() {
        let start = |os, id| {
            let launch = only_launch(os, &pick(id));
            let flags = launch.args[..launch.args.len() - 5].to_vec();
            (launch.program, flags)
        };
        let flags = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            start(Os::Linux, "ghostty"),
            ("/bin/ghostty".into(), flags(&["-e"]))
        );
        assert_eq!(
            start(Os::Linux, "wezterm"),
            ("/bin/wezterm".into(), flags(&["start", "--"]))
        );
        assert_eq!(
            start(Os::Macos, "kitty"),
            (
                "/Applications/net.kovidgoyal.kitty/Contents/MacOS/kitty".into(),
                flags(&[])
            )
        );
        let (program, script) = start(Os::Macos, "iterm2");
        assert_eq!(program, "osascript");
        assert!(script.contains(&"tell application id \"com.googlecode.iterm2\"".into()));
    }

    #[test]
    fn a_known_terminal_that_is_gone_is_an_error_and_stays_listed() {
        let choice = pick("ghostty");
        let error = nothing()
            .chosen(Os::Macos, &choice, &command())
            .unwrap_err();
        assert!(error.contains("Ghostty is not installed"), "{error}");
        assert_eq!(
            nothing().options(Os::Macos, &choice),
            [TerminalOption {
                id: "ghostty".into(),
                name: "Ghostty".into(),
                installed: false
            }]
        );
        assert!(nothing().options(Os::Macos, &Choice::Automatic).is_empty());
    }

    #[test]
    fn a_custom_command_expands_the_placeholder_into_separate_arguments() {
        let launch = only_launch(
            Os::Linux,
            &custom("foot --title 'my agents' {command} --hold"),
        );
        assert_eq!(launch.program, "/bin/foot");
        let mut want: Vec<OsString> = vec!["--title".into(), "my agents".into()];
        want.extend(command());
        want.push("--hold".into());
        assert_eq!(launch.args, want);
    }

    #[test]
    fn a_custom_command_is_never_read_by_a_shell() {
        let launch = only_launch(Os::Linux, &custom("foot $HOME;x `id` {command}"));
        assert_eq!(launch.args[..2], ["$HOME;x", "`id`"]);
    }

    #[test]
    fn a_custom_command_splits_quotes_and_backslashes_by_os() {
        let words = |os, line| split_words(os, line).unwrap();
        assert_eq!(
            words(Os::Linux, r#"a\ b "c \" d" '' 'e\f'"#),
            ["a b", "c \" d", "", "e\\f"]
        );
        assert_eq!(
            words(Os::Windows, r#""C:\a b\t.exe" x"#),
            ["C:\\a b\\t.exe", "x"]
        );
        assert!(split_words(Os::Linux, "a 'b").is_err());
        assert!(split_words(Os::Linux, "a \\").is_err());
    }

    #[test]
    fn refuses_a_custom_command_without_one_program_and_one_placeholder() {
        for bad in [
            "",
            "  ",
            "{command}",
            "'' {command}",
            "foot",
            "foot {command} {command}",
            "foot --run={command}",
            "bin/foot {command}",
        ] {
            assert!(validate(Os::Linux, &custom(bad)).is_err(), "{bad}");
        }
        assert!(validate(Os::Linux, &custom("foot {command}")).is_ok());
        assert!(validate(Os::Linux, &pick("nope")).is_err());
    }

    #[test]
    fn a_custom_program_that_is_not_there_is_named() {
        let error = nothing()
            .chosen(Os::Linux, &custom("foot {command}"), &command())
            .unwrap_err();
        assert!(error.contains("foot"), "{error}");
    }

    #[test]
    fn the_choice_survives_a_restart_and_a_broken_file_is_reported() {
        let dir = std::env::temp_dir().join(format!("ariadne-terminal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("app/terminal.json");
        assert_eq!(read(Os::Linux, &path), Ok(Choice::Automatic));
        for choice in [pick("ghostty"), custom("foot {command}"), Choice::Automatic] {
            write(&path, &choice).unwrap();
            assert_eq!(read(Os::Linux, &path), Ok(choice));
        }
        for bad in [
            "{",
            r#"{"kind":"known","id":"iterm2"}"#,
            r#"{"kind":"custom","command":"foot"}"#,
        ] {
            std::fs::write(&path, bad).unwrap();
            let saved = read(Os::Linux, &path);
            assert!(saved.is_err(), "{bad}");
            assert!(settings(saved).error.is_some(), "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
