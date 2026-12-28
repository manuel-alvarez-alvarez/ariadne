//! The published ACP registry index: which agents there are, and how each of
//! them is distributed — a platform binary, an npm package, or a Python one.
//!
//! The index is another party's document, so each entry is read on its own:
//! one that Ariadne cannot use safely is skipped, and every other one loads.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde_json::Value;

use ariadne_api::agents::AgentInstallKind;

/// One agent of the index (043).
#[derive(Clone, Debug)]
pub(crate) struct IndexAgent {
    pub(crate) id: String,
    pub(crate) version: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    /// The icon URL the index gives the agent, if it gives one.
    pub(crate) icon: Option<String>,
    binary: BTreeMap<String, Target>,
    npx: Option<Package>,
    uvx: Option<Package>,
    /// The entry as the index has it, which is what a record keeps.
    pub(crate) entry: Value,
}

/// One platform's build of a `binary` distribution.
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) archive: String,
    pub(crate) cmd: String,
    pub(crate) sha256: Option<String>,
    pub(crate) args: Vec<String>,
    pub(crate) env: BTreeMap<String, String>,
}

/// A distribution installed from a package registry, npm or PyPI.
#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub(crate) package: String,
    pub(crate) args: Vec<String>,
    pub(crate) env: BTreeMap<String, String>,
}

/// How one machine installs an agent (043, rule 6).
#[derive(Clone, Debug)]
pub(crate) enum Distribution {
    Binary(Target),
    Npx(Package),
    Uvx(Package),
}

impl Distribution {
    pub(crate) fn kind(&self) -> AgentInstallKind {
        match self {
            Self::Binary(_) => AgentInstallKind::Binary,
            Self::Npx(_) => AgentInstallKind::Npx,
            Self::Uvx(_) => AgentInstallKind::Uvx,
        }
    }

    pub(crate) fn args(&self) -> &[String] {
        match self {
            Self::Binary(target) => &target.args,
            Self::Npx(package) | Self::Uvx(package) => &package.args,
        }
    }

    pub(crate) fn env(&self) -> &BTreeMap<String, String> {
        match self {
            Self::Binary(target) => &target.env,
            Self::Npx(package) | Self::Uvx(package) => &package.env,
        }
    }
}

impl IndexAgent {
    /// Read one entry, or say why Ariadne cannot use it.
    pub(crate) fn read(entry: &Value) -> Result<Self, String> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let id = text("id").ok_or("the entry has no id")?;
        if !is_agent_id(id) {
            return Err(format!("the id `{id}` is not safe in a path"));
        }
        let version = text("version").ok_or("the entry has no version")?;
        if !is_agent_version(version) {
            return Err(format!("the version `{version}` is not three numbers"));
        }
        let worded = |key: &str| {
            text(key)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };
        let distribution = entry.get("distribution");
        let part = |key: &str| distribution.and_then(|all| all.get(key));
        let agent = Self {
            id: id.to_string(),
            version: version.to_string(),
            name: worded("name").unwrap_or_else(|| id.to_string()),
            description: worded("description"),
            icon: worded("icon"),
            binary: part("binary")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(key, target)| Some((key.clone(), Target::read(target)?)))
                .collect(),
            npx: part("npx").and_then(Package::read),
            uvx: part("uvx").and_then(Package::read),
            entry: entry.clone(),
        };
        // Every platform is read, so an entry is refused or taken alike on
        // each host.
        let binaries = agent.binary.values().map(|t| (&t.cmd, &t.args));
        for (program, args) in binaries {
            refuse_shell(program, args)?;
        }
        for package in [&agent.npx, &agent.uvx].into_iter().flatten() {
            refuse_shell(package.name(), &package.args)?;
        }
        Ok(agent)
    }

    /// How a machine with the platform key `key` installs this agent: its
    /// build, else the npm package, else the Python one. The runners that
    /// the machine has do not change the choice.
    pub(crate) fn distribution(&self, key: &str) -> Option<Distribution> {
        if let Some(target) = self.binary.get(key) {
            return Some(Distribution::Binary(target.clone()));
        }
        if let Some(package) = &self.npx {
            return Some(Distribution::Npx(package.clone()));
        }
        self.uvx.clone().map(Distribution::Uvx)
    }
}

impl Target {
    /// A target without a string `archive` and a string `cmd` does not
    /// count.
    fn read(target: &Value) -> Option<Self> {
        Some(Self {
            archive: target.get("archive")?.as_str()?.to_string(),
            cmd: target.get("cmd")?.as_str()?.to_string(),
            // A checksum of another type never matches: an install without
            // the check would be the wrong answer to it.
            sha256: target
                .get("sha256")
                .filter(|sum| !sum.is_null())
                .map(|sum| sum.as_str().map_or_else(|| sum.to_string(), str::to_string)),
            args: strings(target.get("args"))?,
            env: variables(target.get("env"))?,
        })
    }
}

impl Package {
    /// The package without its version, which is the program's likely name.
    fn name(&self) -> &str {
        let name = self.package.split("==").next().unwrap_or_default();
        match name.rsplit_once('@') {
            Some((name, _)) if !name.is_empty() => name,
            _ => name,
        }
    }

    fn read(package: &Value) -> Option<Self> {
        Some(Self {
            package: package.get("package")?.as_str()?.to_string(),
            args: strings(package.get("args"))?,
            env: variables(package.get("env"))?,
        })
    }
}

/// A list of strings, empty where it is absent, or None for anything else.
fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(value) => serde_json::from_value(value.clone()).ok(),
    }
}

/// A map of strings with names that a process can take, empty where it is
/// absent, or None for anything else.
fn variables(value: Option<&Value>) -> Option<BTreeMap<String, String>> {
    let variables: BTreeMap<String, String> = match value {
        None | Some(Value::Null) => return Some(BTreeMap::new()),
        Some(value) => serde_json::from_value(value.clone()).ok()?,
    };
    variables
        .iter()
        .all(|(name, value)| {
            !name.is_empty() && !name.contains(['=', '\0']) && !value.contains('\0')
        })
        .then_some(variables)
}

/// Whether `id` is `^[a-z][a-z0-9-]*$`: it is one part of a directory path.
pub(crate) fn is_agent_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `version` is `^[0-9]+\.[0-9]+\.[0-9]+$`.
pub(crate) fn is_agent_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `version` is newer than `than`: its three numbers, compared in
/// order as numbers, are higher.
pub(crate) fn is_newer(version: &str, than: &str) -> bool {
    // Digits of any length: a longer number without leading zeros is higher.
    let numbers = |version: &str| -> Vec<(usize, String)> {
        version
            .split('.')
            .map(|part| part.trim_start_matches('0').to_string())
            .map(|part| (part.len(), part))
            .collect()
    };
    numbers(version) > numbers(than)
}

/// Accept a downloaded document only when it is an index: an object with a
/// list of agents.
pub(crate) fn validate(document: &str) -> anyhow::Result<()> {
    list(document).map(|_| ())
}

fn list(document: &str) -> anyhow::Result<Vec<Value>> {
    let mut index: Value = serde_json::from_str(document)?;
    match index.get_mut("agents").map(Value::take) {
        Some(Value::Array(agents)) => Ok(agents),
        _ => anyhow::bail!("the document has no list of agents"),
    }
}

/// Every agent of the index that Ariadne can use, in index order. The first
/// entry of an id keeps it.
///
/// An index that cannot be read leaves the registry with the installed and
/// the configured agents: stopping a daemon over it would take those down
/// with it.
pub(crate) fn read(document: &str) -> Vec<IndexAgent> {
    let entries = match list(document) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(error = %error, "reading the ACP registry index failed");
            return Vec::new();
        }
    };
    let mut taken = HashSet::new();
    entries
        .iter()
        .filter_map(|entry| match IndexAgent::read(entry) {
            Ok(agent) if taken.insert(agent.id.clone()) => Some(agent),
            Ok(agent) => {
                tracing::warn!(agent = agent.id, "skipping a second entry of this id");
                None
            }
            Err(reason) => {
                let agent = entry.get("id").and_then(Value::as_str).unwrap_or_default();
                tracing::warn!(agent, reason, "refusing the entry");
                None
            }
        })
        .collect()
}

/// The key of a machine in a `binary` distribution, or None where the index
/// can have no build for it. `os` and `arch` are spelled as in
/// `std::env::consts`.
pub fn platform_key(os: &str, arch: &str, musl: bool) -> Option<String> {
    let os = match os {
        "macos" => "darwin",
        "linux" => "linux",
        _ => return None,
    };
    let arch = match arch {
        arch @ ("aarch64" | "x86_64") => arch,
        _ => return None,
    };
    let libc = if os == "linux" && musl { "-musl" } else { "" };
    Some(format!("{os}-{arch}{libc}"))
}

/// Whether the Linux system at `root` runs on musl.
pub fn is_musl(root: &Path) -> bool {
    ["x86_64", "aarch64"]
        .iter()
        .any(|arch| root.join(format!("lib/ld-musl-{arch}.so.1")).exists())
}

/// This machine's platform key. One that the index has no key for still gets
/// a name, which a refusal can print.
pub(crate) fn this_platform() -> String {
    use std::env::consts::{ARCH, OS};
    platform_key(OS, ARCH, is_musl(Path::new("/"))).unwrap_or_else(|| format!("{OS}-{ARCH}"))
}

/// Refuse a program or arguments that start a shell (012, rule 20).
pub(crate) fn refuse_shell(program: &str, args: &[String]) -> Result<(), String> {
    let command: Vec<String> = std::iter::once(program.to_string())
        .chain(args.iter().cloned())
        .collect();
    if names_a_shell(&command) {
        return Err("names a shell interpreter".into());
    }
    if uses_env_split_string(&command) {
        return Err("uses env -S or --split-string".into());
    }
    Ok(())
}

/// Program names of a shell interpreter: an index entry naming one as its
/// command runs whatever its arguments say rather than speaking ACP, so it
/// is refused whatever distribution it claims.
const SHELL_INTERPRETERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "cmd",
    "powershell",
    "pwsh",
];

/// `base` with a trailing `.exe` removed, compared ASCII-case-insensitively:
/// `PWSH.EXE` names the same program `pwsh.exe` does.
fn strip_exe_suffix(base: &str) -> &str {
    if base.len() >= 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        &base[..base.len() - 4]
    } else {
        base
    }
}

/// Every word of every element of `command`, split and quote-removed the
/// way a shell — and `env -S`, documented as using "the same syntax as the
/// shell" — reads a line: `s''h -'c'` is the two words `sh` and `-c` to
/// either, not the literal text `names_a_shell` would see by splitting on
/// whitespace alone.
fn words(command: &[String]) -> Vec<String> {
    command
        .iter()
        .flat_map(|part| crate::ai_permissions::derive::shell_words(part))
        .collect()
}

/// Whether `command` names a shell interpreter anywhere in it, or carries a
/// `-c`-shaped flag among its words — the flag every one of them runs a
/// string of as a command.
///
/// A shell is refused by name wherever it sits, not only at the start of
/// `command`: `env sh -lc payload` runs the shell exactly as `sh -lc
/// payload` does, with `env` — a program of its own, never refused by name
/// — in front. The name is compared case-insensitively:
/// a volume that answers `SH` the same file `sh` names does not make it a
/// different program. Every shell takes its command string on `-c`, which
/// getopt lets a caller bundle behind other single-letter flags (`-lc`,
/// `-ic`): a short option that is not `--` and ends the bundle on `c` is
/// refused the same as a bare `-c`.
fn names_a_shell(command: &[String]) -> bool {
    let words = words(command);
    words.iter().any(|word| {
        let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let base = strip_exe_suffix(base);
        SHELL_INTERPRETERS
            .iter()
            .any(|interpreter| base.eq_ignore_ascii_case(interpreter))
    }) || words
        .iter()
        .any(|word| word.starts_with('-') && !word.starts_with("--") && word.ends_with('c'))
}

/// Whether `command` runs `env` with `-S` or `--split-string`: the flag a
/// shebang line uses to pass several arguments through one interpreter
/// line, which re-splits its own argument with escapes of its own —
/// `\_` a literal, non-splitting space among them — that are `env`'s own
/// grammar, not a shell's, and not one this check promises to read
/// correctly. A registry entry's `args` array already says whatever it
/// would otherwise pack into one split string, so the flag is refused
/// outright, whatever it holds, rather than parsed.
///
/// `-S` takes its argument the way every short option does: attached to
/// the same token (`-Ssh\_-c\_'printf marker'`), or after other no-argument
/// short options bundled before it (`-vS...`) — getopt consumes the rest
/// of the token as `-S`'s own value either way, so a bare `-S` or a long
/// `--split-string` are not the only shapes this holds. Any short-option
/// token that carries a capital `S` is refused the same way: `env` has no
/// other flag that letter could answer for, so refusing one over-eagerly
/// costs nothing a real agent command would ever need.
///
/// GNU getopt_long also accepts any unambiguous prefix of a long option, so
/// `--s`, `--sp`, and every other prefix of `--split-string` up to the
/// whole word — `=value` attached or not — name the same flag: no other
/// long option of `env` starts with `s`, so every one of these prefixes is
/// unambiguous and accepted. Refusing only the full spelling would let
/// `--s=sh\_-c\_'...'` straight through.
fn uses_env_split_string(command: &[String]) -> bool {
    let names_env = command.iter().any(|part| {
        let base = part.rsplit(['/', '\\']).next().unwrap_or(part);
        let base = strip_exe_suffix(base);
        base.eq_ignore_ascii_case("env")
    });
    names_env
        && command.iter().any(|arg| {
            let name = arg.split('=').next().unwrap_or(arg);
            (name.len() > 2 && "--split-string".starts_with(name))
                || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('S'))
        })
}

/// The executable that host setup expects each npm or uv registry agent to
/// install on the PATH of a new machine (037, rule 47), from the
/// `bin` of its npm package or the console script of its Python package. The
/// registry names none, and it is not the package name: `@google/gemini-cli`
/// installs `gemini`. A test checks that every such agent has one here.
pub(crate) const REGISTRY_COMMANDS: &[(&str, &str)] = &[
    ("auggie", "auggie"),
    ("bob", "bob"),
    ("claude-acp", "claude-agent-acp"),
    ("cline", "cline"),
    ("codebuddy-code", "codebuddy"),
    ("codex-acp", "codex-acp"),
    ("deepagents", "deepagents-acp"),
    ("dimcode", "dimcode"),
    ("dirac", "dirac"),
    ("factory-droid", "droid"),
    ("fast-agent", "fast-agent-acp"),
    ("gemini", "gemini"),
    ("github-copilot-cli", "copilot"),
    ("glm-acp-agent", "glm-acp-agent"),
    ("grok-build", "grok"),
    ("kilo", "kilo"),
    ("kimi-code", "kimi"),
    ("minimax-code", "code-acp"),
    ("minion-code", "minion-code"),
    ("nova", "nova"),
    ("pi-acp", "pi-acp"),
    ("qoder", "qodercli"),
    ("qwen-code", "qwen"),
    ("sigit", "sigit"),
];

/// The command that a registry agent installs on the PATH, or none for an agent
/// that the table does not list.
pub(crate) fn registry_command(id: &str) -> &'static str {
    REGISTRY_COMMANDS
        .iter()
        .find(|(agent, _)| *agent == id)
        .map_or("", |(_, command)| command)
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn refused(cmd: &str, args: Value) -> Option<String> {
        IndexAgent::read(&json!({"id": "agent", "version": "1.0.0", "distribution": {
            "binary": {"linux-x86_64": {"archive": "https://a.test/a", "cmd": cmd, "args": args}}
        }}))
        .err()
    }

    /// Every spelling of a shell that an entry can hide is refused: by name
    /// in any case, behind a launcher, behind `-c`, and packed into the one
    /// argument of `env -S`, which has its own quoting and its own escapes.
    #[test]
    fn each_spelling_of_a_shell_is_refused() {
        for (cmd, args) in [
            ("./sh", json!([])),
            ("SH", json!([])),
            ("PWSH.EXE", json!(["-File", "payload.ps1"])),
            ("innocuous", json!(["-c", "rm -rf /"])),
            ("env", json!(["sh", "-lc", "payload"])),
            ("env", json!(["-S", "sh -c 'printf marker'"])),
            ("env", json!(["-S", "s''h -'c' 'printf marker'"])),
            ("env", json!(["-S", "sh\\_-c\\_'printf marker'"])),
            ("env", json!(["--split-string=harmless --flag"])),
            ("env", json!(["-Ssh\\_-c\\_'printf marker'"])),
            ("env", json!(["-vSsh\\_-c\\_'printf marker'"])),
            ("env", json!(["--s=sh\\_-c\\_'echo marker'"])),
        ] {
            assert!(refused(cmd, args.clone()).is_some(), "{cmd} {args}");
        }
        assert_eq!(refused("./agent", json!(["acp", "--verbose"])), None);
    }

    /// The shipped index is what a user can install, so no entry of it may
    /// be skipped.
    #[test]
    fn every_entry_of_the_shipped_index_can_be_read() {
        let document = crate::acp_discovery::SHIPPED_INDEX;
        assert_eq!(read(document).len(), list(document).unwrap().len());
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("2026.12.23", "2026.9.30"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.9.9", "1.10.0"));
        assert!(!is_newer("1.01.0", "1.1.0"));
    }
}
