//! Built-in default texts: the lifecycle prompts, the skills and the
//! workflows Ariadne ships.
//!
//! The one place a default text lives. A lifecycle briefing is read from these
//! constants on every launch and every resume, and no row holds one of its
//! own. A skill is stored with a `NULL` document while it runs on the text
//! here, and a reset drops what was written over it rather than copying a
//! default in. Because nothing is ever copied into the database, rewording a
//! text here reaches every database that never edited it.
//!
//! Each rule is written once, in the layer it belongs to. A system prompt
//! states what a seat owes, from its first read to the call that ends its
//! turn, and says nothing about the work itself — what an agent can do comes
//! from its skills. A skill states how one kind of work is done; for the
//! orchestrator that work is Ariadne's own planning loop, so its playbook is
//! a skill too ([`ORCHESTRATION_SKILL`]). A workflow column states what its
//! agent does with the task, and the skills it does it with. A briefing
//! template carries the values of one goal, task or column and whatever is
//! only true of this moment — the reason a task came back to a column — and
//! nothing of the playbook that reached the agent. A resume is a nudge: where
//! the work stands and what ends it. What every session is told alike — that
//! Ariadne is reached through its MCP tools, whom a question reaches, and how
//! few turns to take — is the MCP server's `instructions`, which every
//! session already receives, and appears in no prompt here. What each seat
//! does when it cannot go on is one line of its own: the orchestrator asks
//! the user, a column's agent gives the task up or hands it back.
//!
//! Every text here is written in ASD-STE100 Simplified Technical English: one
//! instruction to a sentence, the imperative for an instruction, the active
//! voice, sentences that stay short, one meaning per word, a list for a
//! sequence of steps. It is what an agent misreads least and pays fewest
//! tokens for, and each playbook holds the agent to it in turn — the
//! orchestrator for its task descriptions, a column's agent for its step
//! reasons, commit text and failure reasons. That the rule holds for every
//! seat, and for every word an agent writes, is the MCP server's session
//! rules to say, so `STE` is all a text here spells.
//!
//! The texts are kept small on purpose. `size_caps_hold` keeps the lifecycle
//! prompts small, `skill_size_caps_hold` keeps the skills small, and
//! `every_default_text_is_simplified_technical_english` keeps the sentences
//! short across both.

use ariadne_core::{Landing, PromptKind, Seat, SkillScope};

/// A skill Ariadne ships: one document that tells a generic agent how to do
/// one kind of work.
///
/// The document is the whole `SKILL.md` — YAML frontmatter naming the skill
/// and describing it, then the body — in the format Claude Code and Codex both
/// read, so one text serves every agent CLI. It lives beside this crate under
/// `skills/<name>/SKILL.md` and is compiled in, which is what lets a rewritten
/// skill reach every database without a migration.
pub struct BuiltinSkill {
    pub name: &'static str,
    /// What the skill is for.
    pub scope: SkillScope,
    pub document: &'static str,
}

/// The one skill that is the orchestrator's rather than each task agent's: the
/// playbook that splits a task into subtasks and attends them. Only a step with
/// a `subflow` can name it. The name is the whole of the marking —
/// [`crate::Skill::seat`] reads it, no column stores it — and the launcher loads
/// this skill for every orchestrator session.
pub const ORCHESTRATION_SKILL: &str = "orchestration";

/// The skill that keeps an open request moving (pull-requests, workflows): the
/// agent of a landing step whose task lands by a request holds it, and keeps
/// the request until a human merges or closes it. Its seat is a fact of the
/// name, as the orchestrator's is.
pub const PR_BABYSIT_SKILL: &str = "pr-babysit";

/// The skill that lands a reviewed task on its base branch: the agent of a
/// landing step whose task lands by a squash merge holds it.
const MERGE_SKILL: &str = "merge";

/// The skill of the agent of a step with the `landed` gate, by the landing of
/// its task (workflows, "Skill of a landing step").
pub(crate) fn landing_skill(landing: Landing) -> &'static str {
    match landing {
        Landing::Merge => MERGE_SKILL,
        Landing::Pr => PR_BABYSIT_SKILL,
    }
}

/// The skill of a reviewer pull request session (reviewing-a-request): the
/// daemon loads it for every session it starts on an open request that asks for
/// the user's review. Its seat is a fact of the name, as `pr-babysit`'s is.
pub const PR_REVIEWER_SKILL: &str = "pr-reviewer";

/// The skill of an explainer session (explanations): the daemon loads it for
/// every explanation of a change. Its seat is a fact of the name, and nothing
/// is staffed on it.
pub const EXPLAINER_SKILL: &str = "explainer";

/// The skills a fresh database is seeded with, grouped by what they are for:
/// orchestrating a goal, producing work, reviewing it, explaining it,
/// operating what it produced, and the specification tools.
///
/// The catalog is the whole of what an agent can be, so adding a skill here is
/// adding a kind of work Ariadne knows how to staff. Two skills are nobody's to
/// staff: [`ORCHESTRATION_SKILL`] belongs to the orchestrator's seat and
/// [`EXPLAINER_SKILL`] to the explainer's, and the store refuses a task agent
/// staffed on either.
pub const BUILTIN_SKILLS: [BuiltinSkill; 15] = [
    // Orchestrating.
    builtin(
        ORCHESTRATION_SKILL,
        SkillScope::Orchestrate,
        include_str!("../skills/orchestration/SKILL.md"),
    ),
    // Producing.
    builtin(
        "spec-writing",
        SkillScope::Produce,
        include_str!("../skills/spec-writing/SKILL.md"),
    ),
    builtin(
        "coding",
        SkillScope::Produce,
        include_str!("../skills/coding/SKILL.md"),
    ),
    builtin(
        "documentation",
        SkillScope::Produce,
        include_str!("../skills/documentation/SKILL.md"),
    ),
    builtin(
        "research",
        SkillScope::Produce,
        include_str!("../skills/research/SKILL.md"),
    ),
    // Reviewing.
    builtin(
        "code-review",
        SkillScope::Review,
        include_str!("../skills/code-review/SKILL.md"),
    ),
    builtin(
        "architecture-review",
        SkillScope::Review,
        include_str!("../skills/architecture-review/SKILL.md"),
    ),
    builtin(
        PR_REVIEWER_SKILL,
        SkillScope::Review,
        include_str!("../skills/pr-reviewer/SKILL.md"),
    ),
    builtin(
        "spec-review",
        SkillScope::Review,
        include_str!("../skills/spec-review/SKILL.md"),
    ),
    builtin(
        "validation",
        SkillScope::Review,
        include_str!("../skills/validation/SKILL.md"),
    ),
    // Explaining.
    builtin(
        EXPLAINER_SKILL,
        SkillScope::Explain,
        include_str!("../skills/explainer/SKILL.md"),
    ),
    // Operating.
    builtin(
        "conflict-resolution",
        SkillScope::Operate,
        include_str!("../skills/conflict-resolution/SKILL.md"),
    ),
    builtin(
        PR_BABYSIT_SKILL,
        SkillScope::Operate,
        include_str!("../skills/pr-babysit/SKILL.md"),
    ),
    builtin(
        MERGE_SKILL,
        SkillScope::Operate,
        include_str!("../skills/merge/SKILL.md"),
    ),
    // Specifying: one skill for each [`SpecificationTool`], under its name.
    builtin(
        "openspec",
        SkillScope::Specification,
        include_str!("../skills/openspec/SKILL.md"),
    ),
];

const fn builtin(name: &'static str, scope: SkillScope, document: &'static str) -> BuiltinSkill {
    BuiltinSkill {
        name,
        scope,
        document,
    }
}

/// The scope of the shipped skill `name`, or `None` where the catalog has no
/// skill of that name.
pub fn default_skill_scope(name: &str) -> Option<SkillScope> {
    BUILTIN_SKILLS
        .iter()
        .find(|skill| skill.name == name)
        .map(|skill| skill.scope)
}

/// The skills of the specification flow. The daemon adds the skill of the
/// specification tool of the repository to each agent that holds one
/// (specification-tools, "Skill of a specification tool").
const SPECIFICATION_FLOW_SKILLS: [&str; 4] = [
    "spec-writing",
    "spec-review",
    "validation",
    ORCHESTRATION_SKILL,
];

/// The skill to add, after the others, to an agent that holds `skills` in a
/// repository whose specification tool is `tool`: the skill has the name of
/// the tool. `None` where the agent holds no skill of the specification flow,
/// or holds the skill already.
pub fn specification_tool_skill<'a>(skills: &[String], tool: &'a str) -> Option<&'a str> {
    let in_flow = skills
        .iter()
        .any(|skill| SPECIFICATION_FLOW_SKILLS.contains(&skill.as_str()));
    (in_flow && !skills.iter().any(|skill| skill == tool)).then_some(tool)
}

/// The skills that merged into another, each with the skill that took over
/// its work.
///
/// A merge is not a drop. The name here is gone from the catalog, but the
/// work it covered is still done, so the rows that named it are rewritten to
/// the name that does it now ([`crate::Store`] applies this on every open).
/// A task staffed before the merge then reads as the work it did, and the
/// row of the merged skill is left for the prune to take out.
///
/// `testing` merged into `coding`: 92 of 96 staffings of it sat beside
/// `coding` on the same agent, and an agent that wrote the code wrote the
/// tests with it. One document states both, and the orchestrator makes one
/// decision instead of two.
///
/// `spec-review` merged into `code-review` once and is a skill again: it
/// reviews a specification before its code exists (skills-and-staffed-agents,
/// "Merged review and refactoring skills"). So no open rewrites its name.
pub const MERGED_SKILLS: [(&str, &str); 3] = [
    ("testing", "coding"),
    ("refactoring", "coding"),
    ("performance-review", "code-review"),
];

/// The document Ariadne ships under `name`, or `None` where it ships none —
/// which is every skill the user wrote, and those carry their own text.
pub fn default_skill_document(name: &str) -> Option<&'static str> {
    BUILTIN_SKILLS
        .iter()
        .find(|s| s.name == name)
        .map(|s| s.document)
}

/// What Ariadne adds for one shipped skill in one seat: the tools and the
/// calls that skill's plain words stand for there
/// (prompts-and-simplified-technical-english, "Supplement of a skill and a
/// seat").
///
/// A shipped skill names no Ariadne word, so the one document reads the same
/// in any harness. What it means in Ariadne is this text, compiled in from
/// `supplements/<skill>/<seat>.md` beside this crate. No row, route or sync
/// holds one, so no edit of the skill changes it.
pub(crate) struct SkillSupplement {
    pub(crate) skill: &'static str,
    pub(crate) seat: Seat,
    pub(crate) text: &'static str,
}

/// The OpenSpec command that Ariadne runs, at its one pinned version
/// (specification-tools, "Pinned OpenSpec"). A release changes it here alone.
/// A macro, because `concat!` takes no constant.
macro_rules! pinned_openspec {
    () => {
        "npx --yes @fission-ai/openspec@2.5.0"
    };
}

/// The supplement of the `openspec` skill, the same in both of its seats.
const OPENSPEC_SUPPLEMENT: &str = concat!(
    "With `openspec`:\n- The pinned command is `",
    pinned_openspec!(),
    "`. Write the arguments of each call after it.\n\
     - Where the command cannot run because Node is missing, report it as a blocker.\n",
);

/// Every supplement Ariadne ships. A pair of skill and seat that is not here
/// adds no text.
pub(crate) const SKILL_SUPPLEMENTS: [SkillSupplement; 13] = [
    SkillSupplement {
        skill: ORCHESTRATION_SKILL,
        seat: Seat::Orchestrator,
        text: include_str!("../supplements/orchestration/orchestrator.md"),
    },
    SkillSupplement {
        skill: "code-review",
        seat: Seat::Agent,
        text: include_str!("../supplements/code-review/agent.md"),
    },
    SkillSupplement {
        skill: "code-review",
        seat: Seat::Reviewer,
        text: include_str!("../supplements/code-review/reviewer.md"),
    },
    SkillSupplement {
        skill: "spec-review",
        seat: Seat::Agent,
        text: include_str!("../supplements/spec-review/agent.md"),
    },
    SkillSupplement {
        skill: "validation",
        seat: Seat::Agent,
        text: include_str!("../supplements/validation/agent.md"),
    },
    SkillSupplement {
        skill: PR_REVIEWER_SKILL,
        seat: Seat::Reviewer,
        text: include_str!("../supplements/pr-reviewer/reviewer.md"),
    },
    SkillSupplement {
        skill: "pr-babysit",
        seat: Seat::Agent,
        text: include_str!("../supplements/pr-babysit/agent.md"),
    },
    SkillSupplement {
        skill: "pr-babysit",
        seat: Seat::Keeper,
        text: include_str!("../supplements/pr-babysit/keeper.md"),
    },
    SkillSupplement {
        skill: "merge",
        seat: Seat::Agent,
        text: include_str!("../supplements/merge/agent.md"),
    },
    SkillSupplement {
        skill: "conflict-resolution",
        seat: Seat::Agent,
        text: include_str!("../supplements/conflict-resolution/agent.md"),
    },
    SkillSupplement {
        skill: EXPLAINER_SKILL,
        seat: Seat::Explainer,
        text: include_str!("../supplements/explainer/explainer.md"),
    },
    SkillSupplement {
        skill: "openspec",
        seat: Seat::Agent,
        text: OPENSPEC_SUPPLEMENT,
    },
    SkillSupplement {
        skill: "openspec",
        seat: Seat::Orchestrator,
        text: OPENSPEC_SUPPLEMENT,
    },
];

/// The supplement of the shipped skill `skill` in `seat`, or `None` where
/// that pair has none. The caller asks only for a shipped skill: a skill of
/// the user's own gets no supplement, whatever its name.
pub fn skill_supplement(skill: &str, seat: Seat) -> Option<&'static str> {
    SKILL_SUPPLEMENTS
        .iter()
        .find(|s| s.skill == skill && s.seat == seat)
        .map(|s| s.text)
}

/// A workflow Ariadne ships: an ordered list of steps in YAML, parsed by
/// [`ariadne_core::workflow::parse`]. Stored the same way a [`BuiltinSkill`]
/// is: a `NULL` document while it runs on the text here, so a rewording
/// reaches every database without a migration.
pub struct BuiltinWorkflow {
    pub name: &'static str,
    pub document: &'static str,
}

const fn builtin_workflow(name: &'static str, document: &'static str) -> BuiltinWorkflow {
    BuiltinWorkflow { name, document }
}

/// The workflow of a repository that is registered without one
/// (repositories-branches-and-worktrees, "Default workflow of a new
/// repository"). A repository whose default leaves the catalog moves onto it
/// too ("Default workflow at the upgrade").
pub const DEFAULT_WORKFLOW: &str = "specification";

/// The shipped workflow for a small change that needs no specification
/// (workflows, "The develop-review-land workflow").
const SMALL_CHANGE_WORKFLOW: &str = "develop-review-land";

/// The name a review task (reviewing-a-request) records as its workflow. No
/// workflow of the catalog has it: the task's one column is
/// [`pr_operation_step`], fixed by Ariadne, and a workflow of the user's own
/// cannot take the name.
pub(crate) const PR_REVIEW_WORKFLOW: &str = "pr-review";

/// The name a babysit task (babysitting-a-request-by-hand) records as its
/// workflow. No workflow of the catalog has it: the task's one column is
/// [`pr_operation_step`], fixed by Ariadne, and a workflow of the user's own
/// cannot take the name.
pub(crate) const PR_BABYSIT_WORKFLOW: &str = "pr-babysit";

/// The name an operation's task records as its workflow.
pub fn pr_operation_workflow(operation: ariadne_core::workflow::PrOperation) -> &'static str {
    match operation {
        ariadne_core::workflow::PrOperation::Review => PR_REVIEW_WORKFLOW,
        ariadne_core::workflow::PrOperation::Babysit => PR_BABYSIT_WORKFLOW,
    }
}

/// The workflow name of each task that the upgrade made from a goal. Ariadne
/// fixes its one step, so no workflow of the catalog has the name (workflows,
/// "Reserved name of a task from a goal").
pub(crate) const GOAL_TASK_WORKFLOW: &str = "plan-build";

/// Whether `name` is reserved for the tasks of a pull request operation.
pub(crate) fn is_pr_operation_workflow(name: &str) -> bool {
    name == PR_REVIEW_WORKFLOW || name == PR_BABYSIT_WORKFLOW
}

/// The one column of an operation's task (reviewing-a-request,
/// babysitting-a-request-by-hand). Ariadne fixes it: the column loads the
/// operation's own skill, allows the balanced, frontier and flagship ranks, and
/// waits for the request to merge or close.
pub fn pr_operation_step(
    operation: ariadne_core::workflow::PrOperation,
) -> ariadne_core::workflow::WorkflowStep {
    use ariadne_core::models::ModelRank;
    use ariadne_core::workflow::{PrOperation, StepGate, WorkflowStep};
    let (id, title, description, skill) = match operation {
        PrOperation::Review => (
            "review",
            "Review",
            "Review the request and each later push until it merges or closes.",
            PR_REVIEWER_SKILL,
        ),
        PrOperation::Babysit => (
            "babysit",
            "Babysit",
            "Keep the request until it merges or closes.",
            PR_BABYSIT_SKILL,
        ),
    };
    WorkflowStep {
        id: id.to_string(),
        title: title.to_string(),
        description: description.to_string(),
        skills: vec![skill.to_string()],
        ranks: vec![
            ModelRank::Balanced,
            ModelRank::Frontier,
            ModelRank::Flagship,
        ],
        gates: vec![StepGate::RequestMerged],
        ..WorkflowStep::default()
    }
}

/// The two workflows Ariadne ships (workflows, "No other shipped workflow").
/// `specification` is for a change of behavior: a specification is written,
/// reviewed and approved, subtasks build it, and a validation proves the
/// result. `develop-review-land` is for a small change that needs none. Each
/// lands a task as the repository of the task says: on the base branch
/// itself, or by a request a human merges or closes.
pub const BUILTIN_WORKFLOWS: [BuiltinWorkflow; 2] = [
    builtin_workflow(
        DEFAULT_WORKFLOW,
        include_str!("../workflows/specification.yaml"),
    ),
    builtin_workflow(
        SMALL_CHANGE_WORKFLOW,
        include_str!("../workflows/develop-review-land.yaml"),
    ),
];

/// The document Ariadne ships under `name`, or `None` where it ships none —
/// which is every workflow the user wrote, and those carry their own text.
pub fn default_workflow_document(name: &str) -> Option<&'static str> {
    BUILTIN_WORKFLOWS
        .iter()
        .find(|w| w.name == name)
        .map(|w| w.document)
}

pub(crate) struct BuiltinDashboard {
    pub name: &'static str,
    pub document: &'static str,
}
pub(crate) const BUILTIN_DASHBOARDS: [BuiltinDashboard; 1] = [BuiltinDashboard {
    name: "default",
    document: include_str!("../dashboards/default.json"),
}];
pub(crate) fn default_dashboard_document(name: &str) -> Option<&'static str> {
    BUILTIN_DASHBOARDS
        .iter()
        .find(|d| d.name == name)
        .map(|d| d.document)
}

/// The one-line `description` of a `SKILL.md`, which is what the index in an
/// agent's system prompt carries and what a listing shows.
///
/// Read off the YAML frontmatter rather than stored beside it, so a rewritten
/// document cannot disagree with the summary of itself. A document with no
/// frontmatter, or none naming a description, has no summary; the caller says
/// what to show instead.
pub fn skill_summary(document: &str) -> Option<&str> {
    let rest = document.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    rest[..end]
        .lines()
        .find_map(|line| line.trim().strip_prefix("description:"))
        .map(str::trim)
        .filter(|summary| !summary.is_empty())
}

/// The text of a skill `document` that an agent reads.
pub fn skill_text(document: &str) -> String {
    document.to_string()
}

/// The system prompt an agent in `seat` is spawned with.
///
/// It says what the seat owes and nothing about the work itself: what an
/// agent can do comes from the skills it loads, so this text is Ariadne's own
/// and no row overrides it. A pull request reviewer (reviewing-a-request) has a
/// seat text of its own, [`pull_request_system_prompt`], and so does a
/// request's keeper (babysitting-a-request-by-hand),
/// [`pull_request_keeper_system_prompt`]. An explainer (explanations) has its
/// own.
pub fn default_system_prompt(seat: Seat) -> &'static str {
    match seat {
        Seat::Orchestrator => ORCHESTRATOR_SYSTEM_PROMPT,
        Seat::Agent => AGENT_SYSTEM_PROMPT,
        Seat::Reviewer => PULL_REQUEST_REVIEW_SYSTEM_PROMPT,
        Seat::Keeper => PULL_REQUEST_KEEPER_SYSTEM_PROMPT,
        Seat::Explainer => EXPLAINER_SYSTEM_PROMPT,
    }
}

/// The seat text of an agent whose requester is the user: the agent of a
/// task with no parent and no goal, which has no orchestrator
/// (prompts-and-simplified-technical-english, "Requester by the parent of a
/// task"). It is the agent's seat text with the two lines that name the
/// orchestrator changed, so the two texts stay one text.
pub fn user_requester_system_prompt() -> &'static str {
    static TEXT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        AGENT_SYSTEM_PROMPT
            .replace(REPORT_TO_ORCHESTRATOR, REPORT_TO_USER)
            .replace(REQUESTER_ORCHESTRATOR, REQUESTER_USER)
    });
    &TEXT
}

const REPORT_TO_ORCHESTRATOR: &str = "Post the attempts and the suspected cause to the orchestrator, or call `fail_task`. A post can be refused. The refusal gives the reason.";
const REPORT_TO_USER: &str = "Call `fail_task` with the attempts and the suspected cause.";
const REQUESTER_ORCHESTRATOR: &str =
    "The requester is the orchestrator. Reach it with `post_to_session`.";
const REQUESTER_USER: &str =
    "The requester is the user. Ask it only where the session rules permit a question.";

/// The built-in text of `kind`: what every session of that lifecycle step is
/// briefed with, the same for every agent.
pub fn default_prompt_text(kind: PromptKind) -> &'static str {
    match kind {
        PromptKind::OrchestratorBriefing => ORCHESTRATOR_BRIEFING,
        PromptKind::OrchestratorResume => ORCHESTRATOR_RESUME,
        PromptKind::GoalAttention => GOAL_ATTENTION,
        PromptKind::IncomingMessage => INCOMING_MESSAGE,
        PromptKind::StepBriefing => STEP_BRIEFING,
        PromptKind::StepReturn => STEP_RETURN,
        PromptKind::AgentResume => AGENT_RESUME,
    }
}

/// The system prompt of a session that reviews a request (reviewing-a-request):
/// what the seat owes, as [`default_system_prompt`] says it for the task seats.
/// The work itself is the [`PR_REVIEWER_SKILL`] document. The user can ask for
/// a review regardless of authorship or GitHub review assignment
/// (reviewing-a-request).
pub fn pull_request_system_prompt() -> &'static str {
    PULL_REQUEST_REVIEW_SYSTEM_PROMPT
}

/// The briefing a review session starts on: the request, and the values its
/// commands act on.
pub fn pull_request_briefing_prompt() -> &'static str {
    PULL_REQUEST_REVIEW_BRIEFING
}

/// The prompt the daemon wakes a session with when a request has news: one
/// line per thing it has not been told yet, rendered by `forge::news`. The
/// session is the review session of a request (reviewing-a-request), or the
/// agent of the landing step of the task that opened it (workflows).
pub fn pull_request_news_prompt() -> &'static str {
    PULL_REQUEST_NEWS
}

/// The placeholders [`pull_request_briefing_prompt`] and
/// [`pull_request_news_prompt`] are rendered with, by the daemon's
/// `prompts` builders.
pub const PULL_REQUEST_PLACEHOLDERS: [&str; 9] = [
    "title",
    "url",
    "worktree_path",
    "head_branch",
    "base_branch",
    "login",
    "news",
    "head_sha",
    "reviewed_sha",
];

/// The system prompt of a session that keeps a request asked for by hand
/// (babysitting-a-request-by-hand): what the seat owes, as
/// [`default_system_prompt`] says it for the task seats. The work itself is the
/// [`PR_BABYSIT_SKILL`] document, the same one the landing step of a task loads
/// (workflows).
pub fn pull_request_keeper_system_prompt() -> &'static str {
    PULL_REQUEST_KEEPER_SYSTEM_PROMPT
}

/// The briefing a keeper session starts on: the request, its worktree and
/// branch, and how to push a fix to it.
pub fn pull_request_keeper_briefing_prompt() -> &'static str {
    PULL_REQUEST_KEEPER_BRIEFING
}

/// The placeholders [`pull_request_keeper_briefing_prompt`] is rendered
/// with, by the daemon's `prompts` builders. A keeper session is woken with
/// news on [`pull_request_news_prompt`], the same text a review session is.
pub const PULL_REQUEST_KEEPER_PLACEHOLDERS: [&str; 7] = [
    "title",
    "url",
    "worktree_path",
    "branch",
    "base_branch",
    "login",
    "push_command",
];

/// The briefing an explainer session starts on (explanations): the change it
/// explains, and the end of its turn.
pub fn explainer_briefing_prompt() -> &'static str {
    EXPLAINER_BRIEFING
}

/// The placeholders [`explainer_briefing_prompt`] is rendered with, by the
/// daemon's `prompts` builder.
pub const EXPLAINER_PLACEHOLDERS: [&str; 5] =
    ["title", "about", "worktree_path", "base_sha", "head_sha"];

/// The seat text of the orchestrator: the agent of a fan-out step, which
/// splits its task into subtasks and attends them
/// (prompts-and-simplified-technical-english, "Orchestrator seat text").
///
/// The playbook — the steps from reading the task to the end of its
/// subtasks — is the [`ORCHESTRATION_SKILL`] document, which the agent is
/// staffed on as each other step agent is staffed on its skills. So the
/// playbook is editable and resettable like any shipped skill, and this text
/// is Ariadne's own like the agent's. The skill names no Ariadne word: the
/// tool of each step and the model rules are the skill's orchestrator
/// supplement (prompts-and-simplified-technical-english, "Supplement of a
/// skill and a seat").
///
/// What is owed is what no skill edit is allowed to take away: the
/// orchestrator writes no code and changes no file, a point of the
/// specification that it cannot settle goes back with the work and is not
/// decided alone, and the user is asked only when a subtask cannot go on.
/// How to ask is the session rules' (mcp-tool-surface), which every seat
/// reads, so this text names no question tool.
///
/// The rest binds the plain words of its skills to the Ariadne words they
/// stand for ("Ties of the orchestrator seat text"): the requester, a stage,
/// the instructions, the report, and the two step calls that pass the work
/// and return it. The requester here is the user, for a task with no parent.
/// [`subtask_orchestrator_system_prompt`] is the text of each other
/// orchestrator.
const ORCHESTRATOR_SYSTEM_PROMPT: &str = r#"Never write code. Change no file. Decide no open point of the specification alone. Ask the user only when a subtask cannot go on. The requester is the user. A stage is a column. Your instructions are the briefing. The report is the column report. Pass the work with `complete_step`. Return the work with `fail_step`."#;

/// The requester line of [`ORCHESTRATOR_SYSTEM_PROMPT`], and the line that
/// [`subtask_orchestrator_system_prompt`] has in its place.
const ORCHESTRATOR_REQUESTER_USER: &str = "The requester is the user.";
const ORCHESTRATOR_REQUESTER_ORCHESTRATOR: &str =
    "The requester is the orchestrator of your task. Reach it with `post_to_session`.";

/// The seat text of an orchestrator whose task has an orchestrator of its
/// own: the agent of a fan-out step of a subtask
/// (prompts-and-simplified-technical-english, "Requester by the parent of a
/// task"). It is the orchestrator's seat text with the one line that names
/// the requester changed, so the two texts stay one text.
pub fn subtask_orchestrator_system_prompt() -> &'static str {
    static TEXT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        ORCHESTRATOR_SYSTEM_PROMPT.replace(
            ORCHESTRATOR_REQUESTER_USER,
            ORCHESTRATOR_REQUESTER_ORCHESTRATOR,
        )
    });
    &TEXT
}

/// The one task seat text: what the agent of a column owes, whatever the
/// column is. The work of the column is its skills'; what each of the three
/// calls that move the task is for is said here and nowhere else. When the
/// turn ends is the call's own description to say, and how to ask the user
/// is the session rules'. The stop rule is here too, and nowhere else: a
/// column's skill can tell an agent how to fix one thing, never how long to
/// keep trying it. Its last line binds the plain words a shipped skill uses
/// to the Ariadne words they stand for
/// (prompts-and-simplified-technical-english, "Plain words of a shipped
/// skill"), so no skill names the orchestrator, a column or a step call.
const AGENT_SYSTEM_PROMPT: &str = r#"Work only in the task's worktree, on its branch. Do only the work of your current column. Read its skills first.
- Call `complete_step` when your work is done, to send the report and pass the work.
- Call `fail_step` when the previous column must fix something, to return the work.
- Put the report of both calls in `reason`.
- Call `fail_task` when nobody can do the task as written.
- Call `get_task` for a missing value.
- End a turn only with a step call, a blocker post or a question. A turn with none of them stalls the task.
- Never pass `--no-verify` or `-n` to git. When a hook refuses a commit, fix the cause and commit again.
- After three failed attempts at one fix, stop. Post the attempts and the suspected cause to the orchestrator, or call `fail_task`. A post can be refused. The refusal gives the reason.
- The requester is the orchestrator. Reach it with `post_to_session`. Put the text of a post in `body`. A stage is a column. The report is the column report. An update is news."#;

/// First briefing of a column's agent: the task, the column, the values its
/// commands act on, and what the column before it said.
const STEP_BRIEFING: &str = r#"# {task_title}: {step_title} ({step_id})
{task_description}
Column: {step_description}
Skills: {step_skills}
Worktree: {worktree_path}
Branch: {branch}
Base: {base_branch}
Repo: {repo_path}
Previous: {previous_summary}
Do this column now."#;

/// What a column's agent is briefed with when the task comes back to its
/// column: which way it came, and why.
const STEP_RETURN: &str = "Resume \"{task_title}\" at {step_title}. {direction}\nReason: {reason}";

/// What the agent of the current column is nudged with when it has gone
/// quiet with the task still in front of it.
///
/// Four things, and no more: this is not a new request, so there is nothing
/// to plan or narrate; check whether the work the column owes is already
/// done; make the call that ends the column, or go on with the work; and
/// write no reply about the nudge itself, since a reply over the nudge is a
/// turn spent on nothing the task needed.
const AGENT_RESUME: &str = "Not a new request: continue \"{task_title}\" at {step_title}. Check if the work is done. Make the call that ends the column, or go on. Write no reply about this nudge.";

/// Seat text of a reviewer pull request session (reviewing-a-request): what the
/// seat owes, and nothing a layer it already reads says. How to review is the
/// skill's, and the skills header tells every seat to read it; when the turn
/// ends is the briefing's and the news prompt's, which each end on it.
const PULL_REQUEST_REVIEW_SYSTEM_PROMPT: &str = r#"You review one open pull or merge request that the user explicitly asks Ariadne to review. The author can be the user, another person or a bot. The user needs no GitHub review assignment. The request can be a draft. Work only in your worktree, detached at the head of the request. Commit nothing and push nothing."#;

/// Initial briefing of a reviewer pull request session (reviewing-a-request).
const PULL_REQUEST_REVIEW_BRIEFING: &str = r#"# Review pull request: {title}

{url}

## Context
- Worktree (your cwd): {worktree_path}, at {head_sha}
- Branch: {head_branch} onto {base_branch}
- Your login: {login}
- Last reviewed sha: {reviewed_sha}

Review this request. Then end your turn."#;

/// What a session is woken with when a request has news: the news since it
/// was last told, one line each.
const PULL_REQUEST_NEWS: &str = r#"News on "{title}":
{news}

Handle each item. Then end your turn."#;

/// Seat text of a session that keeps a request asked for by hand
/// (babysitting-a-request-by-hand).
const PULL_REQUEST_KEEPER_SYSTEM_PROMPT: &str = r#"You keep one open request the user asked you to keep. Work only in your worktree, on its branch. When the request needs a fix, commit it and push it with the briefing's push command. Ariadne ends this session when the request merges or closes."#;

/// Initial briefing of a keeper session (babysitting-a-request-by-hand): the
/// request, the worktree and branch it works on, and the command that pushes a
/// fix to the request.
const PULL_REQUEST_KEEPER_BRIEFING: &str = r#"# Keep pull request: {title}

{url}

## Context
- Worktree (your cwd): {worktree_path}
- Branch: {branch}, onto {base_branch}
- Your login: {login}
- Push with: {push_command}

Keep this request. End your turn."#;

/// Seat text of the session that explains one change (explanations): what no
/// skill says. How to read and explain is the [`EXPLAINER_SKILL`] document.
const EXPLAINER_SYSTEM_PROMPT: &str =
    r#"You explain one change that the user picked. Ariadne ends this session after you submit."#;

/// Initial briefing of an explainer session (explanations).
const EXPLAINER_BRIEFING: &str = r#"# Explain this change: {title}

{about}

## Context
- Worktree (your cwd): {worktree_path}
- Base: {base_sha}
- Head: {head_sha}

Explain this change. Then end your turn."#;

/// Initial briefing of an orchestrator session: the goal, its workflow with
/// every column, and the repository it works in.
///
/// No numbers. How many tasks a goal takes is what the conversation with the
/// user settles (planning-a-goal), and a cap written down before that
/// conversation could only be a guess the orchestrator then has to plan around.
///
/// The workflow is settled before planning starts — at the goal, not asked
/// task by task — so it is read here rather than asked for. Its columns are
/// what every task is staffed against, one agent each, which is why they are
/// in the one text that starts the plan.
const ORCHESTRATOR_BRIEFING: &str = r#"# Goal: {goal_title}

{goal_description}

Workflow: {workflow}
{columns}

## Repository
{repositories}

In planning, you run in plan mode if your agent has one. The Ariadne tools are permitted in plan mode. The user's approval of the plan ends plan mode. Do not call `ExitPlanMode`."#;

/// What an orchestrator that has gone quiet is picked up with, in both
/// situations there are.
///
/// While the goal is in planning it stands somewhere between the questions
/// and a plan document with no problems, and the document says which. So the
/// nudge starts with a read and names both halves of the work: one that named
/// the document alone would push it past an open question, and one that named
/// a question alone would push it to ask again over an answer it has.
///
/// Once the goal is active the orchestrator is the one agent that outlives
/// its own hand-off, and what it is woken for is on the tasks: one that
/// failed, one that has gone quiet, or a goal with nothing left to do.
const ORCHESTRATOR_RESUME: &str = r#"Continue "{goal_title}". In planning, read the document with `read_plan`. Finish the questions and the document. Then stop. When the goal is under way, read `list_tasks`."#;

/// What the orchestrator of a goal under way is woken with.
///
/// The orchestrator outlives its own hand-off: it stays up for the whole
/// goal, so the user can ask it anything and so the daemon has somebody to
/// tell when a task needs a decision. That decision is the point of this
/// text — a task that failed can be retried, rewritten or given up on, and
/// only the orchestrator holds the plan those choices are made against. A
/// retry starts on the first column and needs an agent on every column,
/// which a task moved onto a workflow may lack.
///
/// The tasks are rendered by the scheduler that noticed them, one line each,
/// because what happened is the daemon's to say and what to do about it is
/// not.
const GOAL_ATTENTION: &str = r#"The tasks of "{goal_title}" need you:

{tasks}

Read them with `list_tasks`. Retry, rewrite or cancel each failed task. Post to the agent of a quiet task with `post_to_session`, or switch its model. A post can be refused. The refusal gives the reason. Call `complete_goal` when every task is done."#;

/// What one agent said to another, as it reaches the recipient's agent.
///
/// The agents talk to each other, and this is the whole of the transport: the
/// runtime hands the message to the agent as a prompt, so it reaches the agent
/// as a turn rather than as something it has to go and look for.
///
/// The sender is named by its column, the task it is of and that task's
/// title. A task staffs one agent per column, so the column names one
/// sender, and it is the address an answer goes to: `{answer_to}` names it.
/// A message with no task, such as the orchestrator's, is named by its seat
/// alone, and `{answer_to}` is empty: there is no address to name.
const INCOMING_MESSAGE: &str = r#"Message from {from}:

{body}

If the message asks a question, answer it{answer_to}. Then go on with your work."#;

/// What the orchestrator is told when an exhausted agent moved to another
/// model on its own (acp-runtime): the column, the task, both models, and that
/// the user hears of it. Rendered by the scheduler that made the switch.
const EXHAUSTED_SWITCH_NOTICE: &str = r#"The {column} agent of "{task_title}" moved from {old} to {new}. The old model ran out. Tell the user."#;

/// The notice an orchestrator is sent when the scheduler moved an exhausted
/// agent to another model.
pub fn exhausted_switch_notice() -> &'static str {
    EXHAUSTED_SWITCH_NOTICE
}

/// What the daemon's next prompt starts with after a turn ended cancelled
/// (acp-runtime). A cancel answers every open permission request `cancelled`,
/// and an agent reads that as the user refusing the call.
const CANCELLED_TURN_NOTE: &str = "Your last turn was cancelled. The cancel stopped its open tool calls. Nobody refused them. Do the work that this turn asks for.";

/// The note the first daemon prompt after a cancelled turn starts with.
pub fn cancelled_turn_note() -> &'static str {
    CANCELLED_TURN_NOTE
}

/// The two STE rules a text can be held to by reading it.
///
/// Every text an agent reads here is ASD-STE100 Simplified Technical English:
/// one instruction to a sentence, the imperative for an instruction, the
/// active voice, short sentences, one meaning per word. Two of those rules
/// are countable — how long a sentence runs, and which words it uses — and
/// both crates that hold agent-facing text count them the same way: the
/// defaults above, and the tool descriptions and session rules of the MCP
/// server in `ariadne-cli`.
pub mod ste {
    /// The words an agent-facing text never uses: the long spelling of a
    /// short word, and the ones that leave an instruction optional or vague.
    pub(crate) const BANNED: [&str; 6] = [
        "utilise",
        "prior to",
        "in order to",
        "ensure",
        "should",
        "may",
    ];

    /// The longest a sentence runs. STE holds a procedure to 20 words and a
    /// description to 25. Every text here is read as a procedure, and the
    /// session rules tell the agents 20, so 20 is the one number.
    pub const MAX_WORDS: usize = 20;

    /// The sentences of `text`, as the rules are read on them.
    ///
    /// A line is a statement of its own — a heading, a bullet, a numbered
    /// step — and a line holding several sentences is cut at every `.`, `!`
    /// or `?` that a space or the end of the line follows. The stop inside
    /// `AGENTS.md` is followed by a letter and cuts nothing, and the `1.` a
    /// step opens on is left alone. A `step 1.` that ends a sentence ends it.
    pub fn sentences(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        for line in text.lines() {
            let (mut start, mut previous) = (0, None);
            for (at, ch) in line.char_indices() {
                let end = at + ch.len_utf8();
                // A closing quote right after the stop belongs to the
                // sentence it closes.
                let end = match line[end..].strip_prefix('"') {
                    Some(_) => end + 1,
                    None => end,
                };
                if matches!(ch, '.' | '!' | '?')
                    && end > start
                    && !(previous.is_some_and(|c: char| c.is_ascii_digit())
                        && line[..at].trim().chars().all(|c| c.is_ascii_digit()))
                    && line[end..].chars().next().is_none_or(|c| c == ' ')
                {
                    out.push(line[start..end].trim());
                    start = end;
                }
                previous = Some(ch);
            }
            out.push(line[start..].trim());
        }
        out.retain(|sentence| !sentence.is_empty());
        out
    }

    /// A markdown document with each wrapped sentence on one line again, so
    /// [`sentences`] reads the sentence and not the fragments a wrap left.
    ///
    /// A line continues the one before it where neither is blank, a
    /// heading or a fence, and it opens no list item of its own. A fenced
    /// block is left out: it holds an example, not a sentence.
    #[cfg(test)]
    pub(crate) fn unwrapped_lines(document: &str) -> String {
        let opens_item = |line: &str| {
            line.starts_with("- ")
                || line
                    .split_once(". ")
                    .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        };
        let mut lines: Vec<String> = Vec::new();
        let mut fenced = false;
        for line in document.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") {
                fenced = !fenced;
                lines.push(String::new());
                continue;
            }
            if fenced {
                continue;
            }
            let continues = lines
                .last()
                .is_some_and(|last| !last.trim().is_empty() && !last.starts_with('#'))
                && !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !opens_item(trimmed);
            match lines.last_mut() {
                Some(last) if continues => {
                    last.push(' ');
                    last.push_str(trimmed);
                }
                _ => lines.push(line.to_string()),
            }
        }
        lines.join("\n")
    }

    /// The first banned word `text` uses, whole and whatever its case.
    pub fn banned_word(text: &str) -> Option<&'static str> {
        let lowered = text.to_lowercase();
        BANNED.into_iter().find(|word| {
            lowered.match_indices(word).any(|(at, _)| {
                let before = lowered[..at].chars().next_back();
                let after = lowered[at + word.len()..].chars().next();
                !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            })
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::SkillSeat;
    use ariadne_core::models::ModelRank;

    /// Every default text there is, named as the test failures name it: the
    /// system prompt of each seat, the template of each prompt kind, and the
    /// texts of a pull request.
    pub(crate) fn all_defaults() -> Vec<(String, &'static str)> {
        Seat::ALL
            .into_iter()
            .map(|seat| {
                (
                    format!("{} system prompt", seat.as_str()),
                    default_system_prompt(seat),
                )
            })
            .chain(
                PromptKind::ALL
                    .into_iter()
                    .map(|kind| (kind.as_str().to_string(), default_prompt_text(kind))),
            )
            .chain(pull_request_texts())
            .chain([
                (
                    "exhausted switch notice".to_string(),
                    exhausted_switch_notice(),
                ),
                ("cancelled turn note".to_string(), cancelled_turn_note()),
                (
                    "explainer briefing".to_string(),
                    explainer_briefing_prompt(),
                ),
            ])
            .collect()
    }

    /// The texts of a review session, of a keeper session and of a
    /// request's news, named for a failure.
    pub(crate) fn pull_request_texts() -> [(String, &'static str); 3] {
        [
            (
                "pull request review briefing".into(),
                pull_request_briefing_prompt(),
            ),
            ("pull request news".into(), pull_request_news_prompt()),
            (
                "pull request keeper briefing".into(),
                pull_request_keeper_briefing_prompt(),
            ),
        ]
    }

    /// Every shipped skill, named the way a failure names it.
    pub(crate) fn all_skills() -> Vec<(String, &'static str)> {
        BUILTIN_SKILLS
            .iter()
            .map(|s| (format!("{} skill", s.name), s.document))
            .collect()
    }

    /// Every supplement Ariadne ships, named the way a failure names it.
    pub(crate) fn all_supplements() -> Vec<(String, &'static str)> {
        SKILL_SUPPLEMENTS
            .iter()
            .map(|s| {
                (
                    format!("{} {} supplement", s.skill, s.seat.as_str()),
                    s.text,
                )
            })
            .collect()
    }

    /// Every shipped workflow document, named the way a failure names it.
    pub(crate) fn all_workflows() -> Vec<(String, &'static str)> {
        BUILTIN_WORKFLOWS
            .iter()
            .map(|w| (format!("{} workflow", w.name), w.document))
            .collect()
    }

    /// `text` with its line wrapping taken out, so a test reads a marker as
    /// the sentence a skill states rather than as the fragment a wrap left on
    /// one line.
    pub(crate) fn unwrapped(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The size a prompt may grow back to, per kind, and in total.
    ///
    /// Every text here is sent to a real agent on a real turn, so what is
    /// spent on prose is not spent on the task. The caps are what stop the
    /// texts creeping back up: a rule restated in a second layer, a procedure
    /// explained twice, a closing paragraph repeating the playbook, all show
    /// up as characters.
    ///
    /// The totals are over the prompt kinds — what a briefing costs per turn
    /// — with the seat texts pinned separately and every text counted again
    /// in a grand total, since a session pays for one of each.
    ///
    /// Their history is a long creep, one cut, and one contraction. The
    /// author's and the reviewer's seat texts grew to 1250 and 1400 for the
    /// division of the checks and the verdict rules, and their briefings,
    /// resumes and the landing procedures of three endings grew beside them
    /// to over 9000 characters of defaults. The workflow columns took every
    /// one of those rules: a column's skills say how its work is done, its
    /// gate says what proves it, and the two step calls move the task. What
    /// is left is one task seat text of 750, three step texts of 300 each,
    /// the orchestrator's three, the message, and the two texts of a pull
    /// request session. Moving a cap is a decision to argue for, never a way
    /// round a failing assertion.
    #[test]
    fn size_caps_hold() {
        // Three step texts, three orchestrator texts and the message.
        const KIND_TOTAL: usize = 1500;
        // Every seat text, every kind and the three pull request texts. It
        // rose from 3400 to 3600 with the agent seat text, for the line that
        // binds the plain words of a shipped skill
        // (prompts-and-simplified-technical-english, "Plain words of a shipped
        // skill"), and to 3800 with the turn-end rule and the field names of
        // the step calls (prompts-and-simplified-technical-english, "Agent seat
        // text"). It rose to 4450 with the two texts of the explainer
        // (explanations), and came down to 4150 when the `explainer` skill took
        // their rules. It rose to 4300 with the orchestrator seat text, which
        // is the text of the agent of a fan-out step now
        // (prompts-and-simplified-technical-english, "Ties of the orchestrator
        // seat text").
        const GRAND_TOTAL: usize = 4300;

        // A cap per seat. The orchestrator's carried its playbook up to
        // 1750; the playbook is the `orchestration` skill now, and 200 holds
        // what is left to the seat text it is. The agent's seven steps fit in
        // 750, and the pull request reviewer's and keeper's one paragraph
        // each in 400. The agent's rose to 950 for the line that binds the
        // plain words of a shipped skill to Ariadne
        // (prompts-and-simplified-technical-english, "Plain words of a shipped
        // skill"): that line is what lets `code-review` and
        // `architecture-review` drop every Ariadne word, so it is paid once per
        // seat rather than per skill. It rose to 1000 for the turn-end rule and
        // the `reason` and `body` field names: a model that guesses a field or
        // ends a turn with no call stalls the task or burns a refused call.
        // The orchestrator's rose from 200 to 350: its agent works a step now,
        // so the text ties the report and the two step calls that pass the
        // work and return it, and it names the requester, which the agent
        // seat text paid for before ("Ties of the orchestrator seat text",
        // "Requester by the parent of a task").
        let system_cap = |seat: Seat| match seat {
            Seat::Agent => 1000,
            Seat::Orchestrator => 350,
            Seat::Reviewer => 400,
            Seat::Keeper => 400,
            Seat::Explainer => 100,
        };
        let cap = |kind: PromptKind| match kind {
            PromptKind::OrchestratorResume | PromptKind::AgentResume => 200,
            _ => 300,
        };

        for (name, text) in all_defaults() {
            println!("{:5}  {name}", text.len());
        }

        for seat in Seat::ALL {
            let text = default_system_prompt(seat);
            assert!(
                text.len() <= system_cap(seat),
                "the {} system prompt is {} characters, over its {}",
                seat.as_str(),
                text.len(),
                system_cap(seat)
            );
        }

        let mut kinds = 0;
        for kind in PromptKind::ALL {
            let text = default_prompt_text(kind);
            kinds += text.len();
            assert!(
                text.len() <= cap(kind),
                "the {} template is {} characters, over its {}",
                kind.as_str(),
                text.len(),
                cap(kind)
            );
        }
        assert!(
            kinds <= KIND_TOTAL,
            "the briefing templates total {kinds} characters, over {KIND_TOTAL}"
        );

        assert!(explainer_briefing_prompt().len() <= 200);

        let mut pull_request = 0;
        for (name, text) in pull_request_texts() {
            pull_request += text.len();
            assert!(
                text.len() <= 400,
                "the {name} is {} characters, over its 400",
                text.len()
            );
        }
        assert!(
            pull_request <= 700,
            "the pull request texts total {pull_request} characters, over 700"
        );

        let grand: usize = all_defaults().iter().map(|(_, text)| text.len()).sum();
        println!("{kinds:5}  every briefing template\n{grand:5}  every default text");
        assert!(
            grand <= GRAND_TOTAL,
            "the defaults total {grand} characters, over {GRAND_TOTAL}"
        );
    }

    /// A cap per supplement, and one over them all
    /// (prompts-and-simplified-technical-english, "Size caps of supplements").
    ///
    /// A supplement rides in the system prompt beside its seat text, so a
    /// session pays for it on the first turn and after every model switch,
    /// the same as the seat text. Each cap is what its text holds today with
    /// a sentence of room, so a rule that creeps back from the skill shows
    /// up here. The agent seat's `code-review` supplement is 300: the diff
    /// call and the two step calls the skill dropped. The reviewer seat's is
    /// 200: one line that hands the round to `pr-reviewer`, and one that
    /// skips the step call. The agent seat's `pr-babysit` supplement is 1,200:
    /// it holds every Ariadne rule the skill gave up for the task seat, which
    /// is how to open the request (the push, the open call, the title and the
    /// body), the read and reply calls, the escalation call, the update of
    /// the base in the primary checkout on a merge, the two ends, the
    /// step call and the failing call, and the retry of a refused open call,
    /// which holds the turn open until the call succeeds, and the step call that opens no request
    /// for a branch with nothing past its base. The keeper seat's is 500: the same
    /// read, reply and escalation calls, the push command of the briefing,
    /// the user as the requester, and an end of turn, with no task tool. The
    /// agent seat's `merge` supplement is 330: the
    /// step call that passes the work with its `merge_commit`, or with `no_change`, and the
    /// `fail_step` call for a failed check. Its `conflict-resolution`
    /// supplement is 140: the one step call, for where no skill invoked it.
    /// The reviewer seat's `pr-reviewer` supplement is 1,100: the calls that
    /// read the request, the diff and the threads, the call that answers a
    /// thread, the one that submits the round, which the skill dropped with
    /// every other Ariadne word, the quiet submit, the `stat` and `path` of
    /// the diff, and the resubmit after a refused location. The orchestrator
    /// seat's `orchestration`
    /// supplement is 1,900: the tool of each playbook step, from
    /// `list_hosts` to `fail_step`, and the model rules, which name the
    /// column ranks, `local` and the ACP agents. The skill dropped all of it
    /// to name no Ariadne word. The cap came down from 2,800 by the 950 of
    /// the form of the plan document, which no agent writes now, and it has
    /// 50 more for the two step calls (prompts-and-simplified-technical-english,
    /// "Caps of the orchestration supplement"). The
    /// explainer seat's `explainer` supplement is 180: the call that reads the
    /// diff with its two filters, and the call that submits. The
    /// `openspec` supplement is 600 in each of its two seats: the pinned
    /// command, and what to do where it cannot run. The agent seat's
    /// `spec-review` supplement is 300 and its `validation` supplement is 350:
    /// the two step calls of each, and the commit of the close before the
    /// pass. The total is
    /// 7,980, the thirteen caps with a sentence of room: it rose from 3,750 by
    /// 1,900 for the orchestrator, 50 for the reviewer's retry rule,
    /// 100 for the diff filters, 180 for the explainer, 1,200 for
    /// `openspec` and 650 for the review and the validation of a
    /// specification. A new pair needs a
    /// cap of its own here, argued the same way, and the total holds them all.
    #[test]
    fn supplement_size_caps_hold() {
        const TOTAL: usize = 7_980;
        let cap = |skill: &str, seat: Seat| match (skill, seat) {
            (ORCHESTRATION_SKILL, Seat::Orchestrator) => 1_900,
            ("code-review", Seat::Agent) => 300,
            ("code-review", Seat::Reviewer) => 200,
            (PR_REVIEWER_SKILL, Seat::Reviewer) => 1_150,
            ("pr-babysit", Seat::Agent) => 1200,
            ("pr-babysit", Seat::Keeper) => 500,
            ("merge", Seat::Agent) => 330,
            ("conflict-resolution", Seat::Agent) => 140,
            (EXPLAINER_SKILL, Seat::Explainer) => 180,
            ("openspec", Seat::Agent | Seat::Orchestrator) => 600,
            ("spec-review", Seat::Agent) => 300,
            ("validation", Seat::Agent) => 350,
            _ => panic!(
                "the {skill} supplement of the {} seat has no cap",
                seat.as_str()
            ),
        };
        let mut total = 0;
        for supplement in &SKILL_SUPPLEMENTS {
            let len = supplement.text.len();
            println!("{len:5}  {} {}", supplement.skill, supplement.seat.as_str());
            total += len;
            assert!(
                len <= cap(supplement.skill, supplement.seat),
                "the {} supplement of the {} seat is {len} characters, over {}",
                supplement.skill,
                supplement.seat.as_str(),
                cap(supplement.skill, supplement.seat)
            );
        }
        assert!(
            total <= TOTAL,
            "the supplements total {total} characters, over {TOTAL}"
        );
    }

    /// A supplement is looked up by the skill and the seat, and a pair with
    /// none gives nothing (prompts-and-simplified-technical-english, "Pair with
    /// no supplement").
    #[test]
    fn a_supplement_is_picked_by_its_skill_and_its_seat() {
        let agent = skill_supplement("code-review", Seat::Agent).unwrap();
        for call in ["`get_diff`", "`fail_step`", "`complete_step`"] {
            assert!(agent.contains(call), "the agent supplement and {call}");
        }
        let reviewer = skill_supplement("code-review", Seat::Reviewer).unwrap();
        assert!(reviewer.contains("`pr-reviewer`"), "{reviewer}");
        for call in ["`fail_step`", "`complete_step`", "`fail_task`"] {
            assert!(
                !reviewer.contains(call),
                "the reviewer supplement and {call}"
            );
        }
        let orchestrator = skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator).unwrap();
        for call in ["`list_hosts`", "`create_task`", "`complete_step`"] {
            assert!(
                orchestrator.contains(call),
                "the orchestrator supplement and {call}"
            );
        }
        assert_eq!(skill_supplement(ORCHESTRATION_SKILL, Seat::Agent), None);
        let pr = skill_supplement(PR_REVIEWER_SKILL, Seat::Reviewer).unwrap();
        for call in [
            "`get_pull_request`",
            "`get_diff`",
            "`list_comments`",
            "`reply_comment`",
            "`resolve_thread`",
            "`escalate_comment`",
            "`submit_review`",
        ] {
            assert!(pr.contains(call), "the pr-reviewer supplement and {call}");
        }
        assert_eq!(skill_supplement(PR_REVIEWER_SKILL, Seat::Agent), None);
        assert_eq!(skill_supplement("code-review", Seat::Orchestrator), None);
        assert_eq!(skill_supplement("code-review", Seat::Keeper), None);
        assert_eq!(skill_supplement("architecture-review", Seat::Agent), None);
        assert_eq!(skill_supplement("coding", Seat::Agent), None);
        let task = skill_supplement("pr-babysit", Seat::Agent).unwrap();
        for call in [
            "`open_pull_request`",
            "`get_pull_request`",
            "`list_comments`",
            "`reply_comment`",
            "`get_comment`",
            "`get_diff`",
            "`escalate_comment`",
            "`complete_step`",
            "`fail_task`",
        ] {
            assert!(
                task.contains(call),
                "the agent babysit supplement and {call}"
            );
        }
        let keeper = skill_supplement("pr-babysit", Seat::Keeper).unwrap();
        for call in [
            "`get_pull_request`",
            "`reply_comment`",
            "`escalate_comment`",
        ] {
            assert!(
                keeper.contains(call),
                "the keeper babysit supplement and {call}"
            );
        }
        for call in [
            "`open_pull_request`",
            "`complete_step`",
            "`fail_step`",
            "`fail_task`",
            "`post_to_session`",
        ] {
            assert!(
                !keeper.contains(call),
                "the keeper babysit supplement names the task tool {call}"
            );
        }
        assert_eq!(skill_supplement("pr-babysit", Seat::Reviewer), None);
        let explainer = skill_supplement(EXPLAINER_SKILL, Seat::Explainer).unwrap();
        for call in ["`get_diff`", "`submit_explanation`"] {
            assert!(
                explainer.contains(call),
                "the explainer supplement and {call}"
            );
        }
        assert_eq!(skill_supplement(EXPLAINER_SKILL, Seat::Agent), None);
    }

    /// How the two rules are read off a text: a line at a time, the stop
    /// after a digit left where it is, and a banned word caught only where
    /// it stands as a word of its own.
    #[test]
    fn the_ste_rules_are_read_off_a_text_line_by_line() {
        assert_eq!(
            ste::sentences("# Head\n1. Run it. Then stop.\n- a bullet"),
            ["# Head", "1. Run it.", "Then stop.", "- a bullet"]
        );
        // A file name and the number a step opens on end no sentence; a
        // number at the end of a sentence still ends it.
        assert_eq!(
            ste::sentences("Read `AGENTS.md` first. Back to step 1. Then push."),
            ["Read `AGENTS.md` first.", "Back to step 1.", "Then push."]
        );

        // A sentence a wrap cut in two is read whole again, a list item
        // stays its own, and a fenced example is left out.
        assert_eq!(
            ste::unwrapped_lines(
                "1. Squash the branch with this:\n   `git commit`.\n2. Push.\n```\nfeat: x\n```"
            ),
            "1. Squash the branch with this: `git commit`.\n2. Push.\n\n"
        );
        // A closing quote ends with the sentence it closes.
        assert_eq!(
            ste::sentences(r#"- "It is done." -> Prove it."#),
            [r#"- "It is done.""#, "-> Prove it."]
        );

        assert_eq!(ste::banned_word("Ensure the tests pass"), Some("ensure"));
        assert_eq!(
            ste::banned_word("Rebase prior to the push"),
            Some("prior to")
        );
        // And a word that only holds one is not one.
        assert_eq!(ste::banned_word("The mayor of the branch"), None);
    }

    /// Every default text is Simplified Technical English, in the two rules
    /// of it a test can read off the text: no sentence runs past
    /// [`ste::MAX_WORDS`], and no sentence uses a word of [`ste::BANNED`].
    /// The shipped skills and the shipped workflow documents are read beside
    /// the defaults: an agent reads every one of them.
    ///
    /// The rules a test cannot read — one instruction to a sentence, the
    /// imperative, the active voice — are what the texts above are written
    /// in, and what a rewrite of one is read against.
    #[test]
    fn every_default_text_is_simplified_technical_english() {
        for (name, text) in all_defaults()
            .into_iter()
            .chain(all_workflows())
            .chain(all_supplements())
        {
            for sentence in ste::sentences(text) {
                let words = sentence.split_whitespace().count();
                assert!(
                    words <= ste::MAX_WORDS,
                    "the {name} runs a sentence of {words} words, over {}: {sentence}",
                    ste::MAX_WORDS
                );
            }
            assert_eq!(
                ste::banned_word(text),
                None,
                "the {name} uses a word STE has no room for"
            );
        }
    }

    /// How Ariadne is reached is the MCP server's `instructions` to say, and
    /// only its: the block that used to be pasted into every system prompt
    /// lives in one place now, and no prompt here repeats it. The skills are
    /// read beside the defaults, since a skill that restated a session rule
    /// would be a second owner of it.
    #[test]
    fn no_default_repeats_what_every_session_is_told_by_the_mcp_server() {
        for (name, text) in all_defaults().into_iter().chain(all_supplements()) {
            for shared in [
                "Reach Ariadne",
                "backticked",
                "Work alone",
                "for a result, a question or a blocker",
                "as few turns as you can",
                "ASD-STE100",
                "before you repeat a discovery",
            ] {
                assert!(
                    !text.contains(shared),
                    "the {name} repeats \"{shared}\", which the MCP instructions state"
                );
            }
        }
    }

    /// A rule that holds for one seat is stated in that seat's prompt, and
    /// only there: the call that gives a task up is the agent's, the ban on
    /// code is the orchestrator's, and the request is the pull request
    /// reviewer's. The two step calls are of the two seats that work a step:
    /// the agent and the orchestrator.
    #[test]
    fn a_seat_rule_is_stated_in_its_own_prompt_alone() {
        for (owner, rule) in [
            (Seat::Agent, "Call `fail_task`"),
            (Seat::Orchestrator, "Never write code"),
            (Seat::Reviewer, "Commit nothing and push nothing"),
        ] {
            for seat in Seat::ALL {
                let prompt = default_system_prompt(seat);
                assert_eq!(
                    prompt.matches(rule).count(),
                    usize::from(seat == owner),
                    "the {} prompt and \"{rule}\"",
                    seat.as_str()
                );
            }
        }
        for call in ["`complete_step`", "`fail_step`"] {
            for seat in Seat::ALL {
                assert_eq!(
                    default_system_prompt(seat).contains(call),
                    matches!(seat, Seat::Agent | Seat::Orchestrator),
                    "the {} prompt and {call}",
                    seat.as_str()
                );
            }
        }
    }

    /// The one task seat text names what the three calls that move a task
    /// are for, and the hook rule: the rules no column's skill is allowed to
    /// take away. The turn-end rule is here too, beside the field of the report.
    #[test]
    fn the_agent_seat_text_moves_the_task_with_the_two_step_calls() {
        let agent = default_system_prompt(Seat::Agent);
        for rule in [
            "Work only in the task's worktree, on its branch.",
            "Do only the work of your current column.",
            "Call `complete_step` when your work is done",
            "Call `fail_step` when the previous column must fix something, to return the work.",
            "Call `fail_task` when nobody can do the task as written.",
            "Never pass `--no-verify` or `-n` to git.",
            "After three failed attempts at one fix, stop.",
        ] {
            assert!(agent.contains(rule), "the agent seat text and \"{rule}\"");
        }
        for gone in ["End your turn", "Do not poll", "`wait_for_user`"] {
            assert!(!agent.contains(gone), "the agent seat text and \"{gone}\"");
        }
        // No retired call is briefed anywhere.
        for (name, text) in all_defaults() {
            for gone in [
                "`request_review`",
                "`submit_verdict`",
                "`pick_winner`",
                "`finish_task`",
                "`wait_for_user`",
                "`withdraw_wait_for_user`",
                "`send_message`",
                "`read_messages`",
            ] {
                assert!(!text.contains(gone), "the {name} names {gone}");
            }
        }
    }

    /// Every text this ticket gave word for word is the text that ships: the
    /// five seat texts, the end of the keeper briefing, the explainer briefing, the last line of a step briefing, an incoming message,
    /// the end of a goal attention and the switch notice
    /// (prompts-and-simplified-technical-english).
    #[test]
    fn the_agreed_texts_ship_word_for_word() {
        assert_eq!(
            default_system_prompt(Seat::Orchestrator),
            "Never write code. Change no file. Decide no open point of the specification alone. Ask the user only when a subtask cannot go on. The requester is the user. A stage is a column. Your instructions are the briefing. The report is the column report. Pass the work with `complete_step`. Return the work with `fail_step`."
        );
        assert_eq!(
            subtask_orchestrator_system_prompt(),
            "Never write code. Change no file. Decide no open point of the specification alone. Ask the user only when a subtask cannot go on. The requester is the orchestrator of your task. Reach it with `post_to_session`. A stage is a column. Your instructions are the briefing. The report is the column report. Pass the work with `complete_step`. Return the work with `fail_step`."
        );
        assert_eq!(
            default_system_prompt(Seat::Agent),
            "Work only in the task's worktree, on its branch. Do only the work of your current column. Read its skills first.\n\
             - Call `complete_step` when your work is done, to send the report and pass the work.\n\
             - Call `fail_step` when the previous column must fix something, to return the work.\n\
             - Put the report of both calls in `reason`.\n\
             - Call `fail_task` when nobody can do the task as written.\n\
             - Call `get_task` for a missing value.\n\
             - End a turn only with a step call, a blocker post or a question. A turn with none of them stalls the task.\n\
             - Never pass `--no-verify` or `-n` to git. When a hook refuses a commit, fix the cause and commit again.\n\
             - After three failed attempts at one fix, stop. Post the attempts and the suspected cause to the orchestrator, or call `fail_task`. A post can be refused. The refusal gives the reason.\n\
             - The requester is the orchestrator. Reach it with `post_to_session`. Put the text of a post in `body`. A stage is a column. The report is the column report. An update is news."
        );
        assert_eq!(
            default_system_prompt(Seat::Reviewer),
            "You review one open pull or merge request that the user explicitly asks Ariadne to review. The author can be the user, another person or a bot. The user needs no GitHub review assignment. The request can be a draft. Work only in your worktree, detached at the head of the request. Commit nothing and push nothing."
        );
        assert_eq!(
            default_system_prompt(Seat::Keeper),
            "You keep one open request the user asked you to keep. Work only in your worktree, on its branch. When the request needs a fix, commit it and push it with the briefing's push command. Ariadne ends this session when the request merges or closes."
        );
        assert!(
            pull_request_keeper_briefing_prompt().ends_with("Keep this request. End your turn.")
        );
        assert_eq!(
            default_system_prompt(Seat::Explainer),
            "You explain one change that the user picked. Ariadne ends this session after you submit."
        );
        assert_eq!(
            explainer_briefing_prompt(),
            "# Explain this change: {title}\n\n{about}\n\n## Context\n- Worktree (your cwd): {worktree_path}\n- Base: {base_sha}\n- Head: {head_sha}\n\nExplain this change. Then end your turn."
        );
        assert!(
            default_prompt_text(PromptKind::StepBriefing)
                .ends_with("Previous: {previous_summary}\nDo this column now.")
        );
        assert_eq!(
            default_prompt_text(PromptKind::IncomingMessage),
            "Message from {from}:\n\n{body}\n\nIf the message asks a question, answer it{answer_to}. Then go on with your work."
        );
        assert!(default_prompt_text(PromptKind::GoalAttention).ends_with(
            "Read them with `list_tasks`. Retry, rewrite or cancel each failed task. Post to the agent of a quiet task with `post_to_session`, or switch its model. A post can be refused. The refusal gives the reason. Call `complete_goal` when every task is done."
        ));
        assert_eq!(
            exhausted_switch_notice(),
            "The {column} agent of \"{task_title}\" moved from {old} to {new}. The old model ran out. Tell the user."
        );
    }

    /// The quiet nudge says four things, and the agent seat text is the one
    /// place a column's agent is told to stop after three failed attempts
    /// at one fix.
    #[test]
    fn the_quiet_nudge_says_four_things_and_the_stop_rule_has_one_owner() {
        let nudge = default_prompt_text(PromptKind::AgentResume);
        for rule in [
            "Not a new request",
            "Check if the work is done.",
            "Make the call that ends the column, or go on.",
            "Write no reply about this nudge.",
        ] {
            assert!(nudge.contains(rule), "the quiet nudge and \"{rule}\"");
        }

        let places = all_defaults()
            .into_iter()
            .chain(all_skills())
            .filter(|(_, text)| text.contains("After three failed attempts at one fix, stop."))
            .map(|(name, _)| name)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            places,
            std::collections::BTreeSet::from(["agent system prompt".to_string()]),
            "the stop rule is stated in {places:?}, not in the agent seat text alone"
        );
    }

    /// The constants are the templates every session runs on, so the
    /// placeholders they name are the ones the assemblers fill in: a token
    /// nothing substitutes would reach an agent as literal text.
    #[test]
    fn every_default_names_only_placeholders_its_kind_can_fill_in() {
        for kind in PromptKind::ALL {
            assert_eq!(
                kind.validate_template(default_prompt_text(kind)),
                Ok(()),
                "the default {} template",
                kind.as_str()
            );
        }
    }

    /// The phases of the orchestrator's playbook, in the order that they run,
    /// in the plain words of the skill (skills-and-staffed-agents, "Steps of
    /// orchestration"): it reads the task, splits its work list, writes each
    /// ticket, staffs each subtask, passes the work so that they start, and
    /// attends them until each one ends. Named once, because two assertions
    /// read them: the skill document holds all of them in this order, and
    /// the seat text holds none.
    pub(crate) const PLAYBOOK_PHASES: [&str; 7] = [
        "Read the task, its specification and the stages of a subtask.",
        "Split the work list into tracer subtasks.",
        "Write each ticket in STE",
        "Staff one agent on every stage that takes one.",
        "Create each subtask with its ticket, its agents and its dependencies. Then",
        "Attend the subtasks until each one ends.",
        "When a subtask fails, retry it, rewrite it, or cancel it.",
    ];

    /// The call of each playbook step, in the order the steps run: the
    /// hosts, the skills, the models, the subtasks, the pass of the step, the
    /// posts, the failed subtasks and the return of a specification that
    /// cannot be built. The skill names no
    /// tool, so the orchestrator seat's `orchestration` supplement holds
    /// these in this order, and the seat text holds none
    /// (prompts-and-simplified-technical-english, "Calls of the orchestration
    /// phases").
    pub(crate) const PLAYBOOK_CALLS: [&str; 10] = [
        "Call `list_hosts` once for the task.",
        "Call `list_skills` once for the task.",
        "Call `list_models` once for each ready host.",
        "Create each subtask with `create_task`.",
        "Then call `complete_step`, with one line for each subtask in `reason`.",
        "Read a task with `get_task` before a post.",
        "Answer an agent with `post_to_session`.",
        "Retry a failed subtask with `retry_task`, rewrite it with `update_task`, or cancel it with `cancel_task`.",
        "Move a struggling agent with `switch_session`, to a model one rank up.",
        "Where the specification cannot be built, call `fail_step` with the defect in `reason`.",
    ];

    /// The supplement holds the call of each step in the order the skill
    /// runs the steps. A call out of order is an orchestrator that creates
    /// a subtask before it knows the hosts.
    #[test]
    fn the_orchestration_supplement_holds_each_steps_call_in_order() {
        let supplement = skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator).unwrap();
        let mut at = 0;
        for call in PLAYBOOK_CALLS {
            let found = supplement[at..]
                .find(call)
                .unwrap_or_else(|| panic!("the supplement has no \"{call}\" after {at}"));
            at += found + call.len();
        }
    }

    /// The seat text carries no playbook step: not one of the phases, not
    /// the call of one, and no numbered step at all — a step that crept back
    /// in would be a rule stated in two layers, and the other copy going
    /// stale under it.
    #[test]
    fn the_orchestrator_seat_text_holds_no_playbook_step() {
        let seat = default_system_prompt(Seat::Orchestrator);
        for phase in PLAYBOOK_PHASES.into_iter().chain(PLAYBOOK_CALLS) {
            assert!(
                !seat.contains(phase),
                "the seat text carries \"{phase}\", which the playbook's"
            );
        }
        assert!(
            !seat.contains('\n') && !seat.contains("1."),
            "the seat text is one line with no step in it: {seat}"
        );
    }

    /// The orchestrator reads a task with `get_task` before it posts to its
    /// agent or moves it, takes each question an agent sends for the user to
    /// the user, and posts the answer back. It decides no point of the
    /// specification alone: it returns the work
    /// (prompts-and-simplified-technical-english, "Orchestrator seat text").
    /// The rule about the specification is the seat's to owe, and the rest are
    /// calls, so they are the supplement's.
    #[test]
    fn the_orchestrator_relays_an_agents_question_and_decides_no_point_alone() {
        let seat = default_system_prompt(Seat::Orchestrator);
        for rule in [
            "Change no file.",
            "Decide no open point of the specification alone.",
            "Ask the user only when a subtask cannot go on.",
            "Return the work with `fail_step`.",
        ] {
            assert!(seat.contains(rule), "the seat text and \"{rule}\"");
        }
        let supplement = skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator).unwrap();
        for rule in [
            "Read a task with `get_task` before a post.",
            "Ask the user each question an agent asks of the user.",
            "Post the answer to the agent.",
        ] {
            assert!(supplement.contains(rule), "the supplement and \"{rule}\"");
        }
    }

    /// An orchestrator is nudged in the situation its goal stands in, and
    /// there are two: a plan being written, and a goal under way. A resume
    /// that asked for the document alone would push an orchestrator past an
    /// open question; one that named planning alone would leave a running
    /// goal unattended.
    #[test]
    fn the_orchestrator_nudge_fits_the_planning_and_the_goal_under_way() {
        let resume = default_prompt_text(PromptKind::OrchestratorResume);
        for phase in [
            "In planning, read the document with `read_plan`",
            "Finish the questions and the document. Then stop",
            "When the goal is under way, read `list_tasks`",
        ] {
            assert!(
                resume.contains(phase),
                "the orchestrator resume and \"{phase}\""
            );
        }
    }

    /// A woken orchestrator is told its three choices for each task, and
    /// what ends the goal.
    #[test]
    fn the_goal_attention_names_the_three_choices_and_the_end() {
        let text = default_prompt_text(PromptKind::GoalAttention);
        for rule in [
            "Read them with `list_tasks`.",
            "Retry, rewrite or cancel each failed task.",
            "Post to the agent of a quiet task with `post_to_session`, or switch its model. A post can be refused. The refusal gives the reason.",
            "Call `complete_goal` when every task is done.",
        ] {
            assert!(text.contains(rule), "the goal attention and \"{rule}\"");
        }
    }

    /// The orchestrator writes no plan document: its plan is the subtasks
    /// that it creates. The supplement names no plan call, no call that ends
    /// a goal and no form of a document (planning-a-goal, "Steps of the
    /// supplement"). The one text that still names a plan call is the resume
    /// of the orchestrator of a goal, which goes with the goal.
    #[test]
    fn the_orchestration_supplement_names_no_plan_call() {
        let supplement = skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator).unwrap();
        for gone in [
            "`read_plan`",
            "`write_plan`",
            "`complete_goal`",
            "```",
            "# Plan",
        ] {
            assert!(!supplement.contains(gone), "{gone}: {supplement}");
        }
        for (name, text) in all_defaults()
            .into_iter()
            .chain(all_skills())
            .chain(all_supplements())
        {
            // The backticked names are every other span of a default: what
            // the odd ones hold is what an agent is told to call.
            for call in text
                .split('`')
                .skip(1)
                .step_by(2)
                .filter(|call| call.ends_with("_plan"))
            {
                assert!(
                    name == PromptKind::OrchestratorResume.as_str() && call == "read_plan",
                    "the {name} names `{call}`"
                );
            }
        }
    }

    /// The orchestrator's own texts name no forge: which way a task lands is
    /// the landing step of the task to say, and the procedure
    /// reaches that column's agent as its skill. A playbook that spelled out
    /// one of the two landings would be a second copy of those details,
    /// going stale on its own. The orchestration skill and its orchestrator
    /// supplement are two of its texts, so they are read here too.
    #[test]
    fn the_orchestrator_is_told_nothing_of_forges() {
        let orchestrator = std::iter::once(default_system_prompt(Seat::Orchestrator))
            .chain(std::iter::once(
                default_skill_document(ORCHESTRATION_SKILL).unwrap(),
            ))
            .chain(skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator))
            .chain(
                PromptKind::for_seat(Seat::Orchestrator)
                    .iter()
                    .map(|kind| default_prompt_text(*kind)),
            )
            .collect::<Vec<_>>()
            .join("\n");
        for forge in ["GitHub", "github", "`gh`", "gh pr", "pull request"] {
            assert!(
                !orchestrator.contains(forge),
                "the orchestrator prompts name {forge}"
            );
        }
    }

    /// The orchestrator briefing names the workflow and its columns where it
    /// used to name a landing, and nothing of the pipeline the columns took
    /// over.
    #[test]
    fn the_orchestrator_briefing_names_the_workflow_and_its_columns() {
        let briefing = default_prompt_text(PromptKind::OrchestratorBriefing);
        assert!(
            briefing.contains("Workflow: {workflow}\n{columns}"),
            "{briefing}"
        );
        for gone in ["landing", "Landing", "author", "reviewer"] {
            assert!(!briefing.contains(gone), "{briefing}");
        }
    }

    /// The orchestrator is told that it plans in plan mode, that the
    /// Ariadne tools are permitted there, that the user's approval ends it, and
    /// not to call `ExitPlanMode` (planning-a-goal, "Plan mode text of the
    /// briefing").
    #[test]
    fn the_orchestrator_briefing_explains_plan_mode() {
        let briefing = default_prompt_text(PromptKind::OrchestratorBriefing);
        for line in [
            "In planning, you run in plan mode if your agent has one.",
            "The Ariadne tools are permitted in plan mode.",
            "The user's approval of the plan ends plan mode.",
            "Do not call `ExitPlanMode`.",
        ] {
            assert!(briefing.contains(line), "{line} is missing from {briefing}");
        }
    }

    /// Each shipped workflow is named once and parses, and it names
    /// only skills the catalog ships: a column staged on a skill
    /// nothing ships would refuse every task of its goal.
    #[test]
    fn every_shipped_workflow_parses_and_stages_shipped_skills() {
        let mut names: Vec<&str> = BUILTIN_WORKFLOWS.iter().map(|w| w.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            BUILTIN_WORKFLOWS.len(),
            "a workflow is listed twice"
        );
        assert!(names.contains(&DEFAULT_WORKFLOW));
        for workflow in &BUILTIN_WORKFLOWS {
            let parsed = ariadne_core::workflow::parse(workflow.document)
                .unwrap_or_else(|e| panic!("{} does not parse: {e}", workflow.name));
            assert_eq!(parsed.name, workflow.name);
            for named in parsed.skills() {
                let skill = named.skill;
                assert!(
                    default_skill_document(skill).is_some(),
                    "{} stages {skill}, which nothing ships",
                    workflow.name
                );
                // Only a fan-out step names the skill of the orchestrator
                // (workflows, "Step that can name orchestration").
                assert_eq!(
                    SkillSeat::of(skill) == SkillSeat::Orchestrator,
                    named.fans_out,
                    "{} names {skill} in {}",
                    workflow.name,
                    named.step
                );
                // Only the review operation's own column loads it.
                assert_ne!(skill, PR_REVIEWER_SKILL, "{} stages {skill}", workflow.name);
            }
        }
    }

    /// The shipped workflows give each column only the capability bands that
    /// its work earns. These bands are the catalog contract, not a parser
    /// example: changing one changes which configured models can staff it.
    /// The last step of each list runs in the session of its first step
    /// (workflows, "Last column of a shipped workflow").
    #[test]
    fn shipped_workflow_rank_bands_match_the_catalog_contract() {
        use ModelRank::{Balanced, Fast, Flagship, Frontier};
        use ariadne_core::workflow::{WorkflowEntry, WorkflowStep};

        fn steps(entries: &[WorkflowEntry]) -> Vec<&WorkflowStep> {
            entries
                .iter()
                .map(|entry| match entry {
                    WorkflowEntry::Step(step) => &**step,
                    include => panic!("a shipped workflow has {include:?}"),
                })
                .collect()
        }
        let bands = |steps: &[&WorkflowStep]| -> Vec<Vec<ModelRank>> {
            steps.iter().map(|step| step.ranks.clone()).collect()
        };
        let small = vec![
            vec![Fast, Balanced, Frontier, Flagship],
            vec![Balanced, Frontier, Flagship],
            vec![],
        ];

        let document = default_workflow_document(SMALL_CHANGE_WORKFLOW).unwrap();
        let workflow = ariadne_core::workflow::parse(document).unwrap();
        let top = steps(&workflow.steps);
        assert_eq!(top.last().unwrap().session.as_deref(), Some("develop"));
        assert_eq!(bands(&top), small);

        let document = default_workflow_document(DEFAULT_WORKFLOW).unwrap();
        let workflow = ariadne_core::workflow::parse(document).unwrap();
        let top = steps(&workflow.steps);
        assert_eq!(top.last().unwrap().session.as_deref(), Some("specify"));
        assert_eq!(
            bands(&top),
            [
                vec![Frontier, Flagship],
                vec![Balanced, Frontier, Flagship],
                vec![Frontier, Flagship],
                vec![Frontier, Flagship],
                vec![],
            ]
        );
        let plan = top.iter().find(|step| step.id == "plan").unwrap();
        let subflow = steps(plan.subflow.as_deref().expect("the subflow of plan"));
        assert_eq!(subflow.last().unwrap().session.as_deref(), Some("develop"));
        assert_eq!(bands(&subflow), small);
    }

    /// Each operation's one column loads that operation's own skill,
    /// allows the balanced, frontier and flagship ranks, and waits for the request to
    /// merge or close; no shipped workflow carries an operation's name.
    #[test]
    fn each_pr_operation_runs_one_fixed_column_and_no_shipped_workflow() {
        use ariadne_core::workflow::{PrOperation, StepGate};
        for (operation, name, column, skill) in [
            (PrOperation::Review, "pr-review", "review", "pr-reviewer"),
            (PrOperation::Babysit, "pr-babysit", "babysit", "pr-babysit"),
        ] {
            let step = pr_operation_step(operation);
            assert_eq!(step.id, column);
            assert_eq!(step.skills, [skill]);
            assert_eq!(
                step.ranks,
                [
                    ModelRank::Balanced,
                    ModelRank::Frontier,
                    ModelRank::Flagship
                ]
            );
            assert_eq!(step.gates, [StepGate::RequestMerged]);
            assert_eq!(pr_operation_workflow(operation), name);
            assert!(default_workflow_document(name).is_none(), "{name} ships");
        }
    }

    #[test]
    fn skill_text_returns_its_document() {
        assert_eq!(skill_text("Ask twice.\n"), "Ask twice.\n");
    }
}
