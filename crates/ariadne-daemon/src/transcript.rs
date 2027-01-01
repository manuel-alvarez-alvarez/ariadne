//! What a session has spent, read from the transcript its agent writes.
//!
//! The ACP prompt response is late and, for Codex, wrong: codex-acp reports
//! the last model request of a turn, not the turn. Codex, Claude Code and
//! Antigravity write the true running figures to disk while the turn runs, in
//! a file keyed by the ACP session id (`agent_sessions.internal_session_id`):
//!
//! - Codex: `$CODEX_HOME/sessions/**/rollout-*<id>.jsonl`, whose
//!   `token_count` lines each carry the session's running total, and the
//!   rollouts of its subagents, which that total leaves out.
//! - Claude Code: `$CLAUDE_CONFIG_DIR/projects/<slug>/<id>.jsonl`, and the
//!   subagent files under `<slug>/<id>/subagents/agent-*.jsonl`, whose
//!   `assistant` lines each carry one model request's usage. The requests that
//!   compact the conversation are under `<slug>/<id>/subagents/model-calls/`.
//! - Antigravity: `~/.gemini/antigravity-cli/brain/<id>/.system_generated/
//!   logs/transcript.jsonl`, whose `PLANNER_RESPONSE` lines each carry one
//!   model request's usage.
//!
//! One [`LaunchTranscript`] reads for one launch, and counts only what that
//! launch spent: a resumed conversation's file already holds what earlier
//! launches spent, and each of them reports under a source of its own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use ariadne_core::TokenUsage;
use serde_json::Value;

/// Where the agents keep their transcripts.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TranscriptHomes {
    /// Codex's home: `$CODEX_HOME`, else `~/.codex`.
    pub codex: PathBuf,
    /// Claude Code's home: `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
    pub claude: PathBuf,
    /// OpenCode's data directory, which holds `opencode.db`:
    /// `$XDG_DATA_HOME/opencode`, else `~/.local/share/opencode`.
    pub opencode: PathBuf,
    /// Antigravity's home: `~/.gemini/antigravity-cli`. Empty in what a
    /// daemon before this field saved for a launch: that launch reads no
    /// Antigravity transcript, because nothing says where it started.
    #[serde(default)]
    pub antigravity: PathBuf,
}

impl TranscriptHomes {
    /// The homes the daemon's own environment names, which its agents inherit.
    pub(crate) fn from_env() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let dir = |var: &str, default: &str| {
            std::env::var_os(var)
                .filter(|value| !value.is_empty())
                .map_or_else(|| home.join(default), PathBuf::from)
        };
        Self {
            codex: dir("CODEX_HOME", ".codex"),
            claude: dir("CLAUDE_CONFIG_DIR", ".claude"),
            opencode: dir("XDG_DATA_HOME", ".local/share").join("opencode"),
            antigravity: home.join(".gemini/antigravity-cli"),
        }
    }
}

/// One launch's reading of its session's transcript.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct LaunchTranscript {
    homes: TranscriptHomes,
    internal_session_id: String,
    cwd: PathBuf,
    /// Whether the launch resumed a conversation: what the file holds when
    /// the launch starts is then an earlier launch's, and not counted.
    resumed: bool,
    /// `resumed`, kept after the first lookup took the baseline.
    #[serde(default)]
    continues: bool,
    /// The prompts that the conversation had before a resumed launch, for
    /// Antigravity alone.
    #[serde(default)]
    earlier_prompts: u64,
    /// The prompts sent before the running turn, where one runs.
    #[serde(default)]
    running: Option<u64>,
    found: Option<Found>,
    /// What the ended turns of the launch spent, for Antigravity alone. Kept
    /// apart from `found`: a turn can end before its transcript exists.
    #[serde(default)]
    ended: EndedTurns,
}

/// What a launch had spent when its last turn ended.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct EndedTurns {
    /// The least it had spent, by the lines and the prompt responses.
    usage: TokenUsage,
    /// The last step on disk at that time, where there was one.
    step: Option<u64>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum Found {
    Codex(CodexRollout),
    Claude(ClaudeTranscript),
    Antigravity(AntigravityTranscript),
}

impl LaunchTranscript {
    /// Start reading for a launch of `internal_session_id` in `cwd`. On a
    /// resume, whatever the file holds now is taken as the baseline.
    pub(crate) fn open(
        homes: TranscriptHomes,
        internal_session_id: &str,
        cwd: &Path,
        resumed: bool,
    ) -> Self {
        let mut transcript = Self {
            homes,
            internal_session_id: internal_session_id.to_string(),
            cwd: cwd.to_path_buf(),
            resumed,
            continues: resumed,
            earlier_prompts: 0,
            running: None,
            found: None,
            ended: EndedTurns::default(),
        };
        transcript.find();
        transcript
    }

    /// What this launch has spent so far by model, or `None` where no
    /// transcript of the session is found. A model the transcript does not
    /// name has an empty name.
    pub(crate) fn usage(&mut self) -> Option<BTreeMap<String, TokenUsage>> {
        if self.found.is_none() {
            self.find();
        }
        match self.found.as_mut()? {
            Found::Codex(rollout) => Some(rollout.read()),
            Found::Claude(transcript) => Some(transcript.read()),
            Found::Antigravity(transcript) => Some(transcript.read(&self.ended, self.running)),
        }
    }

    /// The conversation had `prompts` before this resumed launch.
    pub(crate) fn follows(&mut self, prompts: u64) {
        self.earlier_prompts = prompts;
        if let Some(Found::Antigravity(transcript)) = &mut self.found {
            transcript.earlier_prompts = prompts;
        }
    }

    /// A turn runs whose prompt follows `prompts` of the conversation.
    pub(crate) fn begin_turn(&mut self, prompts: u64) {
        self.running = Some(prompts);
    }

    /// A turn ended whose prompt response reports `turn`, and the launch's
    /// responses add up to `responses`. Antigravity's figures are then never
    /// below the responses', also where a line is not on disk yet. Codex and
    /// Claude Code take nothing from their responses.
    pub(crate) fn end_turn(&mut self, turn: TokenUsage, responses: TokenUsage) {
        if self.found.is_none() {
            self.find();
        }
        self.running = None;
        let (mut lines, mut step) = (TokenUsage::default(), None);
        if let Some(Found::Antigravity(transcript)) = &mut self.found {
            transcript.take_new_lines();
            (lines, step) = (transcript.total(), transcript.last_step());
        }
        self.ended = EndedTurns {
            usage: ended_usage(self.ended.usage, lines, turn, responses),
            step: step.max(self.ended.step),
        };
    }

    /// Whether lines of an ended turn can still arrive: the ended turns spent
    /// more than the lines read hold.
    pub(crate) fn owes_lines(&self) -> bool {
        match &self.found {
            Some(Found::Antigravity(transcript)) => !holds(&transcript.total(), &self.ended.usage),
            Some(_) => false,
            // A launch with no Antigravity home reads no line later.
            None => {
                !self.homes.antigravity.as_os_str().is_empty()
                    && self.ended.usage != TokenUsage::default()
            }
        }
    }

    /// A daemon took this launch over, whose ended turns reported
    /// `responses`: what was saved at the launch's start holds none of them.
    pub(crate) fn took_over(&mut self, responses: TokenUsage) {
        self.ended.usage = responses;
    }

    /// What each model had spent when this launch had spent `past` in all: the
    /// first point of the transcript that holds that much. `None` where there is
    /// no such point. The reading itself does not move.
    pub(crate) fn usage_at(&self, past: &TokenUsage) -> Option<BTreeMap<String, TokenUsage>> {
        let mut reading = self.clone();
        if reading.found.is_none() {
            reading.find();
        }
        match reading.found.as_mut()? {
            Found::Codex(rollout) => rollout.read_to(past),
            Found::Claude(transcript) => transcript.read_to(past),
            // No launch from before there were costs reads one.
            Found::Antigravity(_) => None,
        }
    }

    /// The total cost that the conversation held when this launch began, by the
    /// last `cost-state` line before it. Claude Code writes one where its
    /// process ends in order, and a resume takes its total up from the last one,
    /// or from zero where there is none: measured on Claude Code 2.1.355 on
    /// 2026-12-30. To be asked before the first reading.
    pub(crate) fn carried_usd(&self) -> Option<f64> {
        let Some(Found::Claude(transcript)) = &self.found else {
            return None;
        };
        let mut before = Vec::new();
        File::open(&transcript.main.path)
            .and_then(|file| file.take(transcript.main.offset).read_to_end(&mut before))
            .ok()?;
        before
            .rsplit(|&b| b == b'\n')
            .filter(|line| line.windows(12).any(|part| part == b"\"cost-state\""))
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .find(|line| line.get("type").and_then(Value::as_str) == Some("cost-state"))?
            .get("totalCostUSD")?
            .as_f64()
    }

    /// Look the file up; one found on a resume is read to its end as the
    /// baseline. A file that first appears later is new to this launch.
    fn find(&mut self) {
        // Only the lookup at the launch's start takes a baseline, whether it
        // finds the file or not.
        let baseline = std::mem::take(&mut self.resumed);
        let id = &self.internal_session_id;
        let claude = claude_project_dir(&self.homes.claude, &self.cwd)
            .map(|dir| {
                (
                    dir.join(format!("{id}.jsonl")),
                    dir.join(id).join("subagents"),
                )
            })
            .filter(|(main, _)| main.is_file());
        let antigravity = Some(&self.homes.antigravity)
            .filter(|home| !home.as_os_str().is_empty())
            .map(|home| {
                home.join("brain")
                    .join(id)
                    .join(".system_generated/logs/transcript.jsonl")
            })
            .filter(|path| path.is_file());
        let found = if let Some((main, subagents)) = claude {
            Found::Claude(ClaudeTranscript::new(main, subagents))
        } else if let Some(path) = antigravity {
            Found::Antigravity(AntigravityTranscript::new(
                path,
                self.continues,
                self.earlier_prompts,
            ))
        } else if let Some(path) = codex_rollout(&self.homes.codex.join("sessions"), id) {
            let subagents = CodexSubagents::new(self.homes.codex.join("sessions"), &path, id);
            Found::Codex(CodexRollout {
                subagents: Some(subagents),
                ..CodexRollout::new(path)
            })
        } else {
            return;
        };
        let found = self.found.insert(found);
        if baseline {
            match found {
                Found::Codex(rollout) => rollout.take_baseline(),
                Found::Claude(transcript) => transcript.take_baseline(),
                Found::Antigravity(transcript) => transcript.take_baseline(),
            }
        }
    }
}

/// Whether `usage` holds at least the tokens of `past`, whose cache writes
/// nobody counted.
pub(crate) fn holds(usage: &TokenUsage, past: &TokenUsage) -> bool {
    usage.input_tokens >= past.input_tokens
        && usage.cached_input_tokens >= past.cached_input_tokens
        && usage.output_tokens >= past.output_tokens
}

/// Claude Code's project directory for `cwd`: the real path, with every
/// character other than an ASCII letter or digit made a `-`. Symlinks are
/// resolved first, as Claude Code does: `/tmp/x` is `-private-tmp-x` on
/// macOS.
fn claude_project_dir(claude_home: &Path, cwd: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(cwd).ok()?;
    let slug: String = real
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Some(claude_home.join("projects").join(slug))
}

/// The rollout of `id` anywhere under Codex's `sessions` directory.
fn codex_rollout(dir: &Path, id: &str) -> Option<PathBuf> {
    let suffix = format!("{id}.jsonl");
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if let Some(found) = codex_rollout(&path, id) {
                return Some(found);
            }
        } else if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(&suffix))
        {
            return Some(path);
        }
    }
    None
}

/// A file read a line at a time as it grows: each read hands back the whole
/// lines written since the last, and keeps a line still being written for
/// the next.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Tail {
    path: PathBuf,
    offset: u64,
}

impl Tail {
    fn new(path: PathBuf) -> Self {
        Self { path, offset: 0 }
    }

    /// The whole lines written since the last read, unparsed.
    fn new_bytes(&mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let read = File::open(&self.path).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.offset))?;
            file.read_to_end(&mut bytes)
        });
        if read.is_err() {
            return Vec::new();
        }
        let Some(end) = bytes.iter().rposition(|&b| b == b'\n') else {
            return Vec::new();
        };
        self.offset += end as u64 + 1;
        bytes.truncate(end);
        bytes
    }

    fn new_lines(&mut self) -> Vec<Value> {
        self.new_bytes()
            .split(|&b| b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect()
    }
}

/// A Codex rollout. Each `token_count` line carries a running total, and this
/// launch's figure is what its lines add to it. What a line adds is of the
/// model that the last `turn_context` line names.
///
/// A resume carries the total on, or starts it again from zero in the same
/// file, by the version of Codex. A total that starts again is its line's own
/// `last_token_usage`, the last request alone. In 104690 `token_count` lines
/// read on 2026-12-30, 337 of the 340 totals that started again were that, and
/// 2 of them were above the total before.
///
/// Codex also writes a total again where nothing was spent. A total equal to
/// the last one is of a new request only where a turn began since and the model
/// answered in it: none of the 10 repeats of a first request's total was.
///
/// `input_tokens` already holds `cached_input_tokens`, and `output_tokens`
/// already holds `reasoning_output_tokens`, so neither pair is added. Nor is
/// `cache_write_input_tokens`: in 14156 `token_count` lines of Codex 0.13x
/// rollouts on 2026-09-19, `total_tokens` was always `input_tokens +
/// output_tokens` and `cache_write_input_tokens` always 0. A cache write is
/// part of the prompt, so it stays inside `input_tokens`, and
/// `cached_input_tokens` counts cache reads only.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct CodexRollout {
    tail: Tail,
    /// What each model has spent.
    #[serde(default)]
    models: BTreeMap<String, TokenUsage>,
    /// The model of the turn being written.
    #[serde(default)]
    model: String,
    /// The last total written, an earlier launch's included.
    current: Option<TokenUsage>,
    /// Whether a turn began since that total was first written.
    #[serde(default)]
    began: bool,
    /// Whether the model answered in that turn: the next total is of a new
    /// request, also where it is equal to the last one.
    #[serde(default)]
    answered: bool,
    /// The subagents of the session. None for a subagent's own rollout, and in
    /// what a daemon before this field saved for a launch: its baseline does
    /// not tell the subagents of an earlier launch apart.
    #[serde(default)]
    subagents: Option<CodexSubagents>,
}

/// The rollouts of a Codex session's subagents, nested ones included. Each is a
/// file of its own, whose `session_meta` names the session, and the running
/// total of the session holds none of their tokens: measured on rollouts of
/// Codex 0.156 to 0.180 on 2027-01-01.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct CodexSubagents {
    sessions: PathBuf,
    /// The session's own rollout, which names the session too. Its directory is
    /// named after the day it began, and no subagent has an earlier one.
    own: PathBuf,
    session_id: String,
    rollouts: Vec<CodexRollout>,
    /// The rollouts of other sessions. Not saved: a daemon that takes the launch
    /// over reads their first lines again.
    #[serde(skip)]
    others: HashSet<PathBuf>,
}

impl CodexSubagents {
    fn new(sessions: PathBuf, own: &Path, session_id: &str) -> Self {
        Self {
            sessions,
            own: own.to_path_buf(),
            session_id: session_id.to_string(),
            rollouts: Vec::new(),
            others: HashSet::new(),
        }
    }

    /// Read what each subagent wrote since the last read.
    fn read(&mut self) {
        let sessions = self.sessions.clone();
        self.find_in(&sessions);
        for rollout in &mut self.rollouts {
            rollout.read();
        }
    }

    fn find_in(&mut self, dir: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if self.own.parent().is_some_and(|day| path.as_path() >= day)
                    || self.own.starts_with(&path)
                {
                    self.find_in(&path);
                }
                continue;
            }
            let named = entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"));
            if !named
                || path == self.own
                || self.others.contains(&path)
                || self.rollouts.iter().any(|known| known.tail.path == path)
            {
                continue;
            }
            match codex_parents(&path) {
                Some(parents) if parents.contains(&self.session_id) => {
                    self.rollouts.push(CodexRollout::new(path));
                }
                Some(_) => {
                    self.others.insert(path);
                }
                // Its first line is still being written.
                None => {}
            }
        }
    }
}

/// The sessions that the first line of a rollout says it belongs to, or `None`
/// where that line is not whole yet. A session of its own names itself.
fn codex_parents(path: &Path) -> Option<Vec<String>> {
    let mut line = Vec::new();
    BufReader::new(File::open(path).ok()?)
        .read_until(b'\n', &mut line)
        .ok()?;
    if line.last() != Some(&b'\n') {
        return None;
    }
    let meta: Value = serde_json::from_slice(&line).unwrap_or_default();
    let parents = ["/payload/session_id", "/payload/parent_thread_id"]
        .into_iter()
        .filter_map(|key| meta.pointer(key)?.as_str().map(str::to_string));
    Some(parents.collect())
}

impl CodexRollout {
    fn new(path: PathBuf) -> Self {
        Self {
            tail: Tail::new(path),
            models: BTreeMap::new(),
            model: String::new(),
            current: None,
            began: false,
            answered: false,
            subagents: None,
        }
    }

    /// Take what the file holds as an earlier launch's: its last total and its
    /// model stay, for the lines this launch adds.
    fn take_baseline(&mut self) {
        self.read();
        self.models.clear();
        for subagent in self.subagents.iter_mut().flat_map(|all| &mut all.rollouts) {
            subagent.models.clear();
        }
    }

    fn read(&mut self) -> BTreeMap<String, TokenUsage> {
        for line in self.tail.new_lines() {
            self.take(&line);
        }
        let mut models = self.models.clone();
        if let Some(subagents) = &mut self.subagents {
            subagents.read();
            for (model, usage) in subagents.rollouts.iter().flat_map(|one| &one.models) {
                *models.entry(model.clone()).or_default() += *usage;
            }
        }
        models
    }

    /// Read until this launch has spent `past`, which a daemon counted that
    /// read no subagent.
    fn read_to(&mut self, past: &TokenUsage) -> Option<BTreeMap<String, TokenUsage>> {
        let lines = self.tail.new_lines();
        lines.iter().find(|line| {
            self.take(line);
            holds(&self.models.values().sum(), past)
        })?;
        Some(self.models.clone())
    }

    fn take(&mut self, line: &Value) {
        let Some(payload) = line.get("payload") else {
            return;
        };
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let kind = text(payload, "type");
        match (text(line, "type").as_str(), kind.as_str()) {
            ("turn_context", _) => {
                if let Some(model) = payload.get("model").and_then(Value::as_str) {
                    self.model = model.to_string();
                }
                (self.began, self.answered) = (true, false);
            }
            ("event_msg", "task_started") => (self.began, self.answered) = (true, false),
            ("response_item", "message") => {
                self.answered |= self.began && text(payload, "role") == "assistant";
            }
            ("response_item", kind) => {
                self.answered |= self.began && (kind == "reasoning" || kind.ends_with("_call"));
            }
            (_, "token_count") => self.take_total(payload),
            _ => {}
        }
    }

    fn take_total(&mut self, payload: &Value) {
        let usage = |path: &str| payload.pointer(path).map(codex_token_usage);
        let Some(total) = usage("/info/total_token_usage") else {
            return;
        };
        let request_alone = usage("/info/last_token_usage") == Some(total);
        if self.current == Some(total) && !(request_alone && self.answered) {
            // Nothing was spent. The turn goes on, and its answer can be next.
            return;
        }
        let last = self
            .current
            .filter(|last| {
                !request_alone
                    && total.input_tokens >= last.input_tokens
                    && total.output_tokens >= last.output_tokens
            })
            .unwrap_or_default();
        *self.models.entry(self.model.clone()).or_default() += TokenUsage {
            input_tokens: total.input_tokens - last.input_tokens,
            cached_input_tokens: total
                .cached_input_tokens
                .saturating_sub(last.cached_input_tokens),
            cache_write_input_tokens: total
                .cache_write_input_tokens
                .saturating_sub(last.cache_write_input_tokens),
            output_tokens: total.output_tokens - last.output_tokens,
            ..TokenUsage::default()
        };
        self.current = Some(total);
        (self.began, self.answered) = (false, false);
    }
}

/// One usage object of a Codex `token_count` line.
fn codex_token_usage(usage: &Value) -> TokenUsage {
    let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    TokenUsage {
        input_tokens: count("input_tokens"),
        cached_input_tokens: count("cached_input_tokens"),
        cache_write_input_tokens: count("cache_write_input_tokens"),
        output_tokens: count("output_tokens"),
        ..TokenUsage::default()
    }
}

/// A Claude Code transcript and its subagents' files. One model request is
/// written over as many lines as it has content blocks, each with the same
/// usage, so requests are counted once each by `message.id`
/// ([`claude_request_usage`]).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ClaudeTranscript {
    main: Tail,
    subagents_dir: PathBuf,
    subagents: Vec<Tail>,
    /// The requests written before this launch: an earlier launch's.
    baseline: HashSet<String>,
    /// The model and the usage of each request, by its id.
    requests: HashMap<String, (String, TokenUsage)>,
    /// None in what a daemon before this field saved for a launch: its
    /// baseline does not tell the calls of an earlier launch apart.
    #[serde(default)]
    model_calls: Option<ClaudeModelCalls>,
}

/// The requests that Claude Code makes outside the conversation, which are in
/// neither the main file nor one of a subagent. Each one that compacts the
/// conversation reads all of it. A call is a chain of lines: what was `sent`,
/// with the model, its prompt, and what `came`, with the usage. Measured on
/// Claude Code 2.1.341 to 2.1.358 on 2027-01-01.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ClaudeModelCalls {
    tail: Tail,
    /// The model of the call that each line is of, by the line's `uuid`.
    models: HashMap<String, String>,
}

impl ClaudeModelCalls {
    fn new(subagents_dir: &Path) -> Self {
        Self {
            tail: Tail::new(subagents_dir.join("model-calls/calls.jsonl.record")),
            models: HashMap::new(),
        }
    }

    /// The calls answered since the last read: the id, the model and the usage
    /// of each.
    fn read(&mut self) -> Vec<(String, (String, TokenUsage))> {
        let mut calls = Vec::new();
        for line in self.tail.new_lines() {
            let text = |key: &str| line.pointer(key).and_then(Value::as_str);
            let Some(uuid) = text("/uuid") else {
                continue;
            };
            let model = text("/attachment/sent/model")
                .or_else(|| Some(self.models.get(text("/parentUuid")?)?.as_str()))
                .unwrap_or_default()
                .to_string();
            if let Some(usage) = line
                .pointer("/attachment/came/usage")
                .filter(|usage| usage.is_object())
            {
                let id = text("/attachment/came/requestId").unwrap_or(uuid);
                calls.push((id.to_string(), (model.clone(), claude_request_usage(usage))));
            }
            self.models.insert(uuid.to_string(), model);
        }
        calls
    }
}

impl ClaudeTranscript {
    fn new(main: PathBuf, subagents_dir: PathBuf) -> Self {
        Self {
            main: Tail::new(main),
            model_calls: Some(ClaudeModelCalls::new(&subagents_dir)),
            subagents_dir,
            subagents: Vec::new(),
            baseline: HashSet::new(),
            requests: HashMap::new(),
        }
    }

    fn take_baseline(&mut self) {
        self.read();
        self.baseline
            .extend(self.requests.drain().map(|(id, _)| id));
    }

    fn read(&mut self) -> BTreeMap<String, TokenUsage> {
        for line in self.new_lines() {
            self.take(&line);
        }
        let calls = self.model_calls.as_mut().map(ClaudeModelCalls::read);
        for (id, call) in calls.unwrap_or_default() {
            if !self.baseline.contains(&id) {
                self.requests.insert(id, call);
            }
        }
        self.models()
    }

    /// Read until this launch has spent `past`, which a daemon counted that
    /// read no call outside the conversation. The files take turns by the time
    /// each line was written, as they did while the launch ran.
    fn read_to(&mut self, past: &TokenUsage) -> Option<BTreeMap<String, TokenUsage>> {
        let mut lines = self.new_lines();
        lines.sort_by_cached_key(|line| {
            line.get("timestamp")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        });
        lines
            .iter()
            .find(|line| self.take(line) && holds(&self.models().values().sum(), past))?;
        Some(self.models())
    }

    fn new_lines(&mut self) -> Vec<Value> {
        if let Ok(entries) = std::fs::read_dir(&self.subagents_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let named = entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with("agent-") && name.ends_with(".jsonl"));
                if named && !self.subagents.iter().any(|tail| tail.path == path) {
                    self.subagents.push(Tail::new(path));
                }
            }
        }
        std::iter::once(&mut self.main)
            .chain(self.subagents.iter_mut())
            .flat_map(Tail::new_lines)
            .collect()
    }

    /// Answers whether the line changed what the launch spent.
    fn take(&mut self, line: &Value) -> bool {
        if line.get("type").and_then(Value::as_str) != Some("assistant") {
            return false;
        }
        let (Some(id), Some(usage)) = (
            line.pointer("/message/id").and_then(Value::as_str),
            line.pointer("/message/usage"),
        ) else {
            return false;
        };
        if self.baseline.contains(id) {
            return false;
        }
        let model = line
            .pointer("/message/model")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let request = (model.to_string(), claude_request_usage(usage));
        self.requests.insert(id.to_string(), request.clone()) != Some(request)
    }

    fn models(&self) -> BTreeMap<String, TokenUsage> {
        let mut models: BTreeMap<String, TokenUsage> = BTreeMap::new();
        for (model, usage) in self.requests.values() {
            *models.entry(model.clone()).or_default() += *usage;
        }
        models
    }
}

/// An Antigravity transcript. Each `PLANNER_RESPONSE` line is one model
/// request, and a resume appends to the same file. Its `input_tokens` holds
/// the fresh tokens alone, so the cache reads are added to it. Its
/// `output_tokens` holds the reasoning. Measured on agy 1.6.5 on 2026-12-30.
///
/// A line can be written late. Its `step_index` still says where it belongs:
/// each prompt is a `USER_INPUT` line, and the requests of its turn have the
/// steps after it. The file has one for each prompt of the conversation, so
/// the count of the prompts before it tells a new prompt from an earlier one
/// that is written late, also in a file that was not there before. The line
/// times are whole seconds, which two prompts can share.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct AntigravityTranscript {
    tail: Tail,
    /// Whether the launch resumed the conversation.
    resumed: bool,
    /// The prompts that the conversation had before a resumed launch.
    earlier_prompts: u64,
    /// The last step that a resumed launch found: an earlier launch's.
    baseline: Option<u64>,
    /// The step of a resumed launch's first prompt. Its requests follow it.
    start: Option<u64>,
    /// The steps of the prompts read.
    inputs: BTreeSet<u64>,
    /// The model and the usage of each request read, by its `step_index`,
    /// an earlier launch's included.
    requests: BTreeMap<u64, (String, TokenUsage)>,
}

impl AntigravityTranscript {
    fn new(path: PathBuf, resumed: bool, earlier_prompts: u64) -> Self {
        Self {
            tail: Tail::new(path),
            resumed,
            earlier_prompts,
            baseline: None,
            start: None,
            inputs: BTreeSet::new(),
            requests: BTreeMap::new(),
        }
    }

    fn take_baseline(&mut self) {
        self.take_new_lines();
        self.baseline = self.last_step();
        self.start = None;
    }

    fn last_step(&self) -> Option<u64> {
        let request = self.requests.keys().next_back();
        request.max(self.inputs.last()).copied()
    }

    /// The first prompt that follows `prompts` others and is after `step`,
    /// where one is known.
    fn input_after(&self, step: Option<u64>, prompts: u64) -> Option<u64> {
        self.inputs
            .iter()
            .skip(usize::try_from(prompts).unwrap_or(usize::MAX))
            .find(|input| step.is_none_or(|step| **input > step))
            .copied()
    }

    fn take_new_lines(&mut self) {
        for line in self.tail.new_lines() {
            let count = |key: &str| line.get(key).and_then(Value::as_u64);
            let Some(step) = count("step_index") else {
                continue;
            };
            match line.get("type").and_then(Value::as_str) {
                Some("USER_INPUT") => {
                    self.inputs.insert(step);
                }
                Some("PLANNER_RESPONSE") => {
                    let (Some(input), Some(output)) =
                        (count("input_tokens"), count("output_tokens"))
                    else {
                        continue;
                    };
                    let cached = count("cache_read_tokens").unwrap_or(0);
                    let model = line.get("model").and_then(Value::as_str);
                    let usage = TokenUsage {
                        input_tokens: input + cached,
                        cached_input_tokens: cached,
                        output_tokens: output,
                        ..TokenUsage::default()
                    };
                    self.requests
                        .insert(step, (model.unwrap_or_default().to_string(), usage));
                }
                _ => {}
            }
        }
        if self.resumed && self.start.is_none() {
            self.start = self.input_after(self.baseline, self.earlier_prompts);
        }
    }

    /// The requests of this launch: all of them, or those after its first
    /// prompt where it resumed, so that a late line of an earlier launch is
    /// not counted.
    fn own(&self) -> impl Iterator<Item = (&u64, &(String, TokenUsage))> {
        self.requests
            .iter()
            .filter(|(step, _)| !self.resumed || self.start.is_some_and(|start| **step > start))
    }

    fn total(&self) -> TokenUsage {
        self.own().map(|(_, (_, usage))| *usage).sum()
    }

    /// What the lines hold by model. What the launch spent beyond them names
    /// no model: the ended turns, and the requests on disk of the running
    /// one, are the least it spent. That entry is there also when it is zero,
    /// so that a line that arrives late moves its tokens from it to the
    /// line's model.
    fn read(&mut self, ended: &EndedTurns, running: Option<u64>) -> BTreeMap<String, TokenUsage> {
        self.take_new_lines();
        let mut models: BTreeMap<String, TokenUsage> = BTreeMap::new();
        for (_, (model, usage)) in self.own() {
            *models.entry(model.clone()).or_default() += *usage;
        }
        let lines = self.total();
        let input = running.and_then(|prompts| self.input_after(ended.step, prompts));
        let running: TokenUsage = match input {
            Some(input) => self
                .own()
                .filter(|(step, _)| **step > input)
                .map(|(_, (_, usage))| *usage)
                .sum(),
            None => TokenUsage::default(),
        };
        let beyond = |ended: u64, running: u64, lines: u64| (ended + running).saturating_sub(lines);
        let ended = &ended.usage;
        *models.entry(String::new()).or_default() += TokenUsage {
            input_tokens: beyond(ended.input_tokens, running.input_tokens, lines.input_tokens),
            cached_input_tokens: beyond(
                ended.cached_input_tokens,
                running.cached_input_tokens,
                lines.cached_input_tokens,
            ),
            output_tokens: beyond(
                ended.output_tokens,
                running.output_tokens,
                lines.output_tokens,
            ),
            ..TokenUsage::default()
        };
        place_cache_writes(&mut models, ended.cache_write_input_tokens);
        models
    }
}

/// Give the `writes` to models whose input holds them, the one that names no
/// model first. A cache write is a part of the input, which no line tells
/// apart: a model with more cache tokens than input would pay for them twice.
fn place_cache_writes(models: &mut BTreeMap<String, TokenUsage>, mut writes: u64) {
    for usage in models.values_mut() {
        let room = usage.input_tokens.saturating_sub(usage.cached_input_tokens);
        usage.cache_write_input_tokens = writes.min(room);
        writes -= usage.cache_write_input_tokens;
    }
}

/// What a launch had spent when a turn ended: the turn's response adds `turn`
/// to the last ended figure, or to the earlier responses where a daemon that
/// took the launch over has none. The `lines` can hold more, such as the
/// requests of a turn whose response reports no usage.
fn ended_usage(
    ended: TokenUsage,
    lines: TokenUsage,
    turn: TokenUsage,
    responses: TokenUsage,
) -> TokenUsage {
    let add = |ended: u64, responses: u64, turn: u64, lines: u64| {
        lines.max(ended.max(responses.saturating_sub(turn)) + turn)
    };
    TokenUsage {
        input_tokens: add(
            ended.input_tokens,
            responses.input_tokens,
            turn.input_tokens,
            lines.input_tokens,
        ),
        cached_input_tokens: add(
            ended.cached_input_tokens,
            responses.cached_input_tokens,
            turn.cached_input_tokens,
            lines.cached_input_tokens,
        ),
        // No line says what was written to the cache.
        cache_write_input_tokens: add(
            ended.cache_write_input_tokens,
            responses.cache_write_input_tokens,
            turn.cache_write_input_tokens,
            0,
        ),
        output_tokens: add(
            ended.output_tokens,
            responses.output_tokens,
            turn.output_tokens,
            lines.output_tokens,
        ),
        ..TokenUsage::default()
    }
}

/// What one model request of Claude Code's cost, off the `message.usage` of an
/// `assistant` line.
///
/// Input is `input_tokens` + `cache_read_input_tokens` +
/// `cache_creation_input_tokens`, cached is the cache reads alone, and the
/// cache writes are `cache_creation_input_tokens`.
fn claude_request_usage(usage: &Value) -> TokenUsage {
    let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let cached_input_tokens = count("cache_read_input_tokens");
    let cache_write_input_tokens = count("cache_creation_input_tokens");
    TokenUsage {
        input_tokens: count("input_tokens") + cached_input_tokens + cache_write_input_tokens,
        cached_input_tokens,
        cache_write_input_tokens,
        output_tokens: count("output_tokens"),
        ..TokenUsage::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{LaunchTranscript, TranscriptHomes, claude_project_dir};
    use ariadne_core::TokenUsage;
    use serde_json::json;
    use std::io::Write;
    use std::path::Path;

    fn homes(dir: &Path) -> TranscriptHomes {
        TranscriptHomes {
            codex: dir.join("codex"),
            claude: dir.join("claude"),
            opencode: dir.join("opencode"),
            antigravity: dir.join("antigravity"),
        }
    }

    /// What every model of the transcript has spent together.
    fn spent(transcript: &mut LaunchTranscript) -> Option<TokenUsage> {
        Some(transcript.usage()?.values().sum())
    }

    fn token_count(input: u64, cached: u64, output: u64) -> String {
        json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
            "total_token_usage": {"input_tokens": input, "cached_input_tokens": cached,
                "cache_write_input_tokens": 0, "output_tokens": output},
            "last_token_usage": {"input_tokens": 1, "cached_input_tokens": 1, "output_tokens": 1},
        }}})
        .to_string()
    }

    fn append(path: &Path, lines: &[String]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    fn rollout(dir: &Path) -> std::path::PathBuf {
        dir.join("codex/sessions/2026/09/19/rollout-2026-09-19T10-00-00-abc.jsonl")
    }

    #[test]
    fn a_codex_restart_inside_one_launch_adds_its_segments() {
        let dir = tempfile::tempdir().unwrap();
        append(
            &rollout(dir.path()),
            &[
                token_count(100, 50, 10),
                token_count(300, 200, 30),
                token_count(40, 20, 4),
            ],
        );
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 340,
                cached_input_tokens: 220,
                output_tokens: 34,
                ..TokenUsage::default()
            })
        );
    }

    #[test]
    fn a_resumed_launch_counts_only_what_it_appends() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &[token_count(300, 200, 30)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        assert_eq!(spent(&mut transcript), Some(TokenUsage::default()));
        append(&rollout(dir.path()), &[token_count(40, 20, 4)]);
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 40,
                cached_input_tokens: 20,
                output_tokens: 4,
                ..TokenUsage::default()
            })
        );
    }

    /// A `token_count` line whose last request spent `request`, of a total that
    /// holds it.
    fn token_count_after(total: [u64; 3], request: [u64; 3]) -> String {
        let usage = |[input, cached, output]: [u64; 3]| {
            json!({"input_tokens": input, "cached_input_tokens": cached,
                   "output_tokens": output})
        };
        json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
            "total_token_usage": usage(total), "last_token_usage": usage(request)}}})
        .to_string()
    }

    /// Codex 0.179.0 takes the total up from the last line of the rollout. The
    /// first line of the resumed launch then holds what the launch before spent.
    #[test]
    fn a_resumed_codex_total_that_carries_on_leaves_the_earlier_launch_out() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &[token_count(300, 200, 30)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        append(
            &rollout(dir.path()),
            &[token_count_after([340, 220, 34], [40, 20, 4])],
        );
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 40,
                cached_input_tokens: 20,
                output_tokens: 4,
                ..TokenUsage::default()
            })
        );
    }

    /// An earlier Codex starts the total again, and its first request can be
    /// larger than all that the launch before spent.
    #[test]
    fn a_resumed_codex_total_that_starts_again_above_the_last_one_counts_whole() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &[token_count(300, 200, 30)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        let first = token_count_after([500, 400, 50], [500, 400, 50]);
        append(&rollout(dir.path()), &[first.clone(), first]);
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 500,
                cached_input_tokens: 400,
                output_tokens: 50,
                ..TokenUsage::default()
            })
        );
    }

    fn turn(model: &str) -> [String; 2] {
        [
            json!({"type": "turn_context", "payload": {"model": model}}).to_string(),
            json!({"type": "response_item", "payload": {"type": "message", "role": "assistant"}})
                .to_string(),
        ]
    }

    /// The first request of the resumed launch spends what the first request
    /// of the launch before did, to the token.
    #[test]
    fn a_resumed_codex_total_equal_to_the_last_one_is_a_new_request() {
        let dir = tempfile::tempdir().unwrap();
        let first = token_count_after([300, 200, 30], [300, 200, 30]);
        append(&rollout(dir.path()), &turn("gpt-one"));
        append(&rollout(dir.path()), std::slice::from_ref(&first));
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        // Codex can write the last total again when a turn begins.
        let [began, answered] = turn("gpt-two");
        append(&rollout(dir.path()), &[began, first.clone()]);
        assert_eq!(spent(&mut transcript), Some(TokenUsage::default()));

        // The answer of that same turn. Its total twice is one request.
        append(&rollout(dir.path()), &[answered, first.clone(), first]);
        assert_eq!(
            transcript.usage().unwrap()["gpt-two"],
            TokenUsage {
                input_tokens: 300,
                cached_input_tokens: 200,
                output_tokens: 30,
                ..TokenUsage::default()
            }
        );
    }

    /// A daemon from before the costs read 300 tokens of this rollout. All of
    /// them are of the first model, whatever was written since.
    #[test]
    fn the_past_usage_of_a_codex_launch_is_what_its_total_was_spent_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = rollout(dir.path());
        append(&path, &turn("gpt-one"));
        append(&path, &[token_count(100, 0, 1), token_count(300, 0, 3)]);
        append(&path, &turn("gpt-two"));
        append(&path, &[token_count(301, 0, 3)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        let past = |input| TokenUsage {
            input_tokens: input,
            output_tokens: 3,
            ..TokenUsage::default()
        };
        assert_eq!(
            transcript.usage_at(&past(300)),
            Some([("gpt-one".to_string(), past(300))].into())
        );
        assert_eq!(transcript.usage_at(&past(302)), None, "it never got there");
        assert_eq!(
            spent(&mut transcript),
            Some(past(301)),
            "the reading is as it was"
        );
    }

    /// The subagent's first request came between the two of the main file. The
    /// past usage holds its cache writes, which the past counters do not name.
    #[test]
    fn the_past_usage_of_a_claude_launch_follows_the_times_of_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        let line = |time: &str, id: &str, model: &str, usage: [u64; 2]| {
            json!({"type": "assistant", "timestamp": time, "message": {
                "id": id, "model": model, "usage": {
                    "input_tokens": usage[0], "cache_creation_input_tokens": usage[1]}}})
            .to_string()
        };
        append(
            &project.join("abc.jsonl"),
            &[
                line("2026-12-30T10:00:00.000Z", "msg_1", "opus", [1, 99]),
                line("2026-12-30T10:00:02.000Z", "msg_3", "opus", [1, 0]),
            ],
        );
        append(
            &project.join("abc/subagents/agent-a.jsonl"),
            &[
                line("2026-12-30T10:00:01.000Z", "msg_2", "haiku", [10, 40]),
                line("2026-12-30T10:00:03.000Z", "msg_4", "haiku", [7, 0]),
            ],
        );
        let transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        let past = TokenUsage {
            input_tokens: 150,
            ..TokenUsage::default()
        };
        let of = |input_tokens, cache_write_input_tokens| TokenUsage {
            input_tokens,
            cache_write_input_tokens,
            ..TokenUsage::default()
        };
        assert_eq!(
            transcript.usage_at(&past),
            Some(
                [
                    ("opus".to_string(), of(100, 99)),
                    ("haiku".to_string(), of(50, 40))
                ]
                .into()
            )
        );
    }

    #[test]
    fn a_rollout_that_first_appears_after_a_resumed_launch_starts_is_all_new() {
        let dir = tempfile::tempdir().unwrap();
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        append(&rollout(dir.path()), &[token_count(40, 20, 4)]);
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 40,
                cached_input_tokens: 20,
                output_tokens: 4,
                ..TokenUsage::default()
            })
        );
    }

    fn assistant(id: &str, input: u64, read: u64, created: u64, output: u64) -> String {
        json!({"type": "assistant", "message": {"id": id, "usage": {
            "input_tokens": input, "cache_read_input_tokens": read,
            "cache_creation_input_tokens": created, "output_tokens": output,
        }}})
        .to_string()
    }

    #[test]
    fn a_resumed_claude_launch_counts_only_the_requests_it_adds() {
        let dir = tempfile::tempdir().unwrap();
        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        let file = project.join("abc.jsonl");
        append(
            &file,
            &[
                assistant("msg_1", 1, 100, 10, 5),
                assistant("msg_2", 2, 200, 20, 6),
            ],
        );
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        append(
            &file,
            &[
                assistant("msg_3", 3, 300, 30, 7),
                assistant("msg_2", 2, 200, 20, 6),
            ],
        );
        assert_eq!(
            spent(&mut transcript),
            Some(TokenUsage {
                input_tokens: 333,
                cached_input_tokens: 300,
                cache_write_input_tokens: 30,
                output_tokens: 7,
                ..TokenUsage::default()
            })
        );
    }

    #[test]
    fn a_resumed_claude_launch_carries_the_last_total_its_conversation_saved() {
        let dir = tempfile::tempdir().unwrap();
        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        let file = project.join("abc.jsonl");
        let saved = |usd: f64| json!({"type": "cost-state", "totalCostUSD": usd}).to_string();
        let open = |resumed| {
            LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), resumed).carried_usd()
        };
        append(&file, &[assistant("msg_1", 1, 0, 0, 1)]);
        assert_eq!(open(true), None, "a killed process saved nothing");
        append(
            &file,
            &[saved(1.5), saved(3.0), assistant("msg_2", 1, 0, 0, 1)],
        );
        assert_eq!(open(true), Some(3.0));
        assert_eq!(open(false), None, "nothing is before a new conversation");
    }

    #[test]
    fn a_line_still_being_written_waits_for_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = rollout(dir.path());
        append(&path, &[token_count(1, 0, 1)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        let whole = token_count(9, 0, 9);
        let (head, rest) = whole.split_at(20);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(head.as_bytes())
            .unwrap();
        assert_eq!(spent(&mut transcript).unwrap().input_tokens, 1);
        append(&path, &[rest.to_string()]);
        assert_eq!(spent(&mut transcript).unwrap().input_tokens, 9);
    }

    #[test]
    fn no_transcript_reads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        assert_eq!(spent(&mut transcript), None);
    }

    #[test]
    fn a_claude_project_is_named_after_the_real_path() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.dir");
        std::fs::create_dir(&real).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let canonical = std::fs::canonicalize(&real).unwrap();
        let expected: String = canonical.to_string_lossy().replace(['/', '.', '_'], "-");
        assert!(expected.ends_with("-real-dir"));
        assert_eq!(
            claude_project_dir(Path::new("/c"), &link),
            Some(Path::new("/c/projects").join(expected))
        );
    }

    fn antigravity(dir: &Path) -> std::path::PathBuf {
        dir.join("antigravity/brain/abc/.system_generated/logs/transcript.jsonl")
    }

    fn planner_response(step: u64, input: u64) -> String {
        json!({"step_index": step, "type": "PLANNER_RESPONSE", "model": "gemini",
            "input_tokens": input, "cache_read_tokens": 0, "output_tokens": 0})
        .to_string()
    }

    /// A prompt line. All of them have one time.
    fn user_input(step: u64) -> String {
        json!({"step_index": step, "type": "USER_INPUT",
            "created_at": "2026-12-30T10:00:00Z"})
        .to_string()
    }

    fn input(input_tokens: u64) -> TokenUsage {
        TokenUsage {
            input_tokens,
            ..TokenUsage::default()
        }
    }

    #[test]
    fn an_antigravity_turn_with_no_reported_usage_keeps_its_requests() {
        let dir = tempfile::tempdir().unwrap();
        append(&antigravity(dir.path()), &[planner_response(1, 100)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        // A cancelled turn, whose response reports nothing.
        transcript.end_turn(input(0), input(0));
        append(&antigravity(dir.path()), &[planner_response(2, 20)]);
        // The next turn spent 50, and only 20 of them are on disk.
        transcript.end_turn(input(50), input(50));
        assert_eq!(spent(&mut transcript), Some(input(150)));
    }

    #[test]
    fn a_launch_saved_before_the_antigravity_home_reads_no_antigravity_transcript() {
        let dir = tempfile::tempdir().unwrap();
        append(&antigravity(dir.path()), &[planner_response(1, 100)]);
        let transcript = LaunchTranscript::open(homes(dir.path()), "none", dir.path(), false);
        let mut saved = serde_json::to_value(&transcript).unwrap();
        saved["homes"]
            .as_object_mut()
            .unwrap()
            .remove("antigravity");
        saved["internal_session_id"] = json!("abc");
        let mut transcript: LaunchTranscript = serde_json::from_value(saved).unwrap();
        assert_eq!(spent(&mut transcript), None);
    }

    #[test]
    fn a_resumed_antigravity_launch_takes_no_earlier_prompt_of_the_same_second() {
        let dir = tempfile::tempdir().unwrap();
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        transcript.follows(1);
        // Found only now, before the launch's own prompt is written.
        append(
            &antigravity(dir.path()),
            &[user_input(0), planner_response(1, 100)],
        );
        assert_eq!(spent(&mut transcript), Some(input(0)));
        append(
            &antigravity(dir.path()),
            &[user_input(2), planner_response(3, 20)],
        );
        assert_eq!(spent(&mut transcript), Some(input(20)));
    }

    #[test]
    fn antigravity_cache_writes_are_a_part_of_one_models_input() {
        let dir = tempfile::tempdir().unwrap();
        append(&antigravity(dir.path()), &[planner_response(1, 1500)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        let turn = TokenUsage {
            cache_write_input_tokens: 500,
            ..input(1500)
        };
        transcript.end_turn(turn, turn);
        let models = transcript.usage().unwrap();
        assert_eq!(models["gemini"], turn);
        assert_eq!(models[""], TokenUsage::default());
    }

    #[test]
    fn a_launch_with_no_antigravity_home_owes_no_lines() {
        let dir = tempfile::tempdir().unwrap();
        let mut homes = homes(dir.path());
        homes.antigravity = std::path::PathBuf::new();
        let mut transcript = LaunchTranscript::open(homes, "abc", dir.path(), false);
        transcript.end_turn(input(100), input(100));
        assert!(!transcript.owes_lines());
    }

    /// The record of one compaction request, as Claude Code 2.1.355 writes it.
    fn compaction(id: &str, model: &str, usage: Option<[u64; 4]>) -> [String; 3] {
        let usage = usage.map(|[fresh, read, written, output]| {
            json!({"input_tokens": fresh, "cache_read_input_tokens": read,
                   "cache_creation_input_tokens": written, "output_tokens": output})
        });
        [
            json!({"type": "attachment", "uuid": format!("{id}-sent"), "parentUuid": null,
                "attachment": {"type": "model_call", "source": "compact",
                    "sent": {"model": model}}}),
            json!({"type": "user", "uuid": format!("{id}-prompt"),
                "parentUuid": format!("{id}-sent"), "message": {"role": "user"}}),
            json!({"type": "attachment", "uuid": format!("{id}-came"),
                "parentUuid": format!("{id}-prompt"),
                "attachment": {"type": "model_call", "source": "compact",
                    "came": {"requestId": id, "usage": usage}}}),
        ]
        .map(|line| line.to_string())
    }

    #[test]
    fn a_claude_compaction_counts_once_at_its_own_model() {
        let dir = tempfile::tempdir().unwrap();
        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        append(
            &project.join("abc.jsonl"),
            &[assistant("msg_1", 1, 100, 10, 5)],
        );
        let calls = project.join("abc/subagents/model-calls/calls.jsonl.record");
        append(
            &calls,
            &compaction("req_1", "opus", Some([1733, 362_171, 3712, 6015])),
        );
        append(&calls, &compaction("req_2", "opus", None));
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        let compacted = TokenUsage {
            input_tokens: 367_616,
            cached_input_tokens: 362_171,
            cache_write_input_tokens: 3712,
            output_tokens: 6015,
            ..TokenUsage::default()
        };
        assert_eq!(transcript.usage().unwrap()["opus"], compacted);
        assert_eq!(transcript.usage().unwrap()["opus"], compacted);
        assert_eq!(spent(&mut transcript).unwrap().input_tokens, 367_727);
    }

    #[test]
    fn a_resumed_claude_launch_leaves_an_earlier_compaction_out() {
        let dir = tempfile::tempdir().unwrap();
        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        append(
            &project.join("abc.jsonl"),
            &[assistant("msg_1", 1, 0, 0, 5)],
        );
        let calls = project.join("abc/subagents/model-calls/calls.jsonl.record");
        append(&calls, &compaction("req_1", "opus", Some([100, 0, 0, 0])));
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        append(&calls, &compaction("req_2", "opus", Some([20, 0, 0, 0])));
        assert_eq!(spent(&mut transcript), Some(input(20)));
    }

    /// The first line of the rollout of a subagent of `session`.
    fn subagent_of(session: &str) -> String {
        json!({"type": "session_meta", "payload": {"id": "child", "session_id": session,
            "parent_thread_id": session}})
        .to_string()
    }

    fn rollout_of(dir: &Path, day: &str, id: &str) -> std::path::PathBuf {
        dir.join(format!(
            "codex/sessions/2026/09/{day}/rollout-2026-09-{day}T10-05-00-{id}.jsonl"
        ))
    }

    #[test]
    fn a_codex_launch_counts_the_subagents_of_its_session() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &turn("gpt-one"));
        append(&rollout(dir.path()), &[token_count(300, 0, 0)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), false);
        assert_eq!(spent(&mut transcript), Some(input(300)));

        // It starts on the next day, and its first line is still being written.
        let child = rollout_of(dir.path(), "20", "child");
        let first = subagent_of("abc");
        std::fs::create_dir_all(child.parent().unwrap()).unwrap();
        std::fs::write(&child, &first[..20]).unwrap();
        append(
            &rollout_of(dir.path(), "19", "other"),
            &[subagent_of("other"), token_count(7000, 0, 0)],
        );
        assert_eq!(spent(&mut transcript), Some(input(300)));

        append(&child, &[first[20..].to_string()]);
        append(&child, &turn("gpt-two"));
        append(&child, &[token_count(40, 0, 0)]);
        assert_eq!(
            transcript.usage(),
            Some(
                [
                    ("gpt-one".to_string(), input(300)),
                    ("gpt-two".to_string(), input(40))
                ]
                .into()
            )
        );
        append(&child, &[token_count(50, 0, 0)]);
        assert_eq!(spent(&mut transcript), Some(input(350)));
    }

    #[test]
    fn a_resumed_codex_launch_leaves_earlier_subagents_out() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &[token_count(300, 0, 0)]);
        let child = rollout_of(dir.path(), "19", "child");
        append(&child, &[subagent_of("abc"), token_count(40, 0, 0)]);
        let mut transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        assert_eq!(spent(&mut transcript), Some(input(0)));
        append(&child, &[token_count(45, 0, 0)]);
        assert_eq!(spent(&mut transcript), Some(input(5)));
    }

    /// The rollout of a session names itself in its first line, as a subagent
    /// names its session.
    #[test]
    fn a_codex_launch_that_a_daemon_takes_over_counts_its_own_rollout_once() {
        let dir = tempfile::tempdir().unwrap();
        let own = rollout(dir.path());
        let meta = json!({"type": "session_meta",
            "payload": {"id": "abc", "session_id": "abc"}});
        append(&own, &[meta.to_string(), token_count(300, 0, 0)]);
        let child = rollout_of(dir.path(), "19", "child");
        append(&child, &[subagent_of("abc"), token_count(40, 0, 0)]);
        let taken_over = |resumed| {
            let transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), resumed);
            let saved = serde_json::to_value(&transcript).unwrap();
            serde_json::from_value::<LaunchTranscript>(saved).unwrap()
        };
        assert_eq!(spent(&mut taken_over(false)), Some(input(340)));
        let mut resumed = taken_over(true);
        assert_eq!(spent(&mut resumed), Some(input(0)));
        append(&own, &[token_count(320, 0, 0)]);
        append(&child, &[token_count(45, 0, 0)]);
        assert_eq!(spent(&mut resumed), Some(input(25)));
    }

    /// The baseline that an earlier daemon saved holds no subagent and no
    /// compaction, so nothing tells those of an earlier launch apart.
    #[test]
    fn a_launch_saved_by_an_earlier_daemon_keeps_its_files() {
        let dir = tempfile::tempdir().unwrap();
        append(&rollout(dir.path()), &[token_count(300, 0, 0)]);
        let transcript = LaunchTranscript::open(homes(dir.path()), "abc", dir.path(), true);
        let mut saved = serde_json::to_value(&transcript).unwrap();
        let rollout = saved["found"]["Codex"].as_object_mut().unwrap();
        rollout.remove("subagents").unwrap();
        append(
            &rollout_of(dir.path(), "19", "child"),
            &[subagent_of("abc"), token_count(40, 0, 0)],
        );
        let mut transcript: LaunchTranscript = serde_json::from_value(saved).unwrap();
        assert_eq!(spent(&mut transcript), Some(input(0)));

        let project = claude_project_dir(&dir.path().join("claude"), dir.path()).unwrap();
        append(
            &project.join("def.jsonl"),
            &[assistant("msg_1", 1, 0, 0, 5)],
        );
        let transcript = LaunchTranscript::open(homes(dir.path()), "def", dir.path(), true);
        let mut saved = serde_json::to_value(&transcript).unwrap();
        let claude = saved["found"]["Claude"].as_object_mut().unwrap();
        claude.remove("model_calls").unwrap();
        append(
            &project.join("def/subagents/model-calls/calls.jsonl.record"),
            &compaction("req_1", "opus", Some([100, 0, 0, 0])),
        );
        let mut transcript: LaunchTranscript = serde_json::from_value(saved).unwrap();
        assert_eq!(spent(&mut transcript), Some(input(0)));
    }
}
