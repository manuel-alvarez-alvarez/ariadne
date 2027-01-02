use super::template::assert_names_no_ariadne_word;
use super::*;

/// A skill scopes its checks to what its step changed.
#[test]
fn a_skill_scopes_its_own_checks_to_what_the_task_changed() {
    for (name, step) in [
        (
            "coding",
            "Run the checks of what you changed at the committed revision.",
        ),
        (
            "code-review",
            "Run the tests of the files the diff changes, once for this verdict.",
        ),
        (
            "pr-babysit",
            "For a fix batch, run the tests, the lint and the format check of the files the batch changed.",
        ),
        (
            "pr-babysit",
            "For a base update with no fix, run no check: the hook and the forge run them.",
        ),
        (
            "coding",
            "For a code behavior change, write a failing test first",
        ),
        ("coding", "Run that test alone, never the suite around it."),
        (
            "coding",
            "For prose, inspect the diff and run the relevant existing checks.",
        ),
        (
            "coding",
            "Send the report. End it with one line per Criteria number and the proof for that criterion.",
        ),
        (
            "conflict-resolution",
            "Run the checks of what you resolved.",
        ),
    ] {
        let document = unwrapped(default_skill_document(name).unwrap());
        assert!(
            document.contains(step),
            "the {name} skill does not say \"{step}\""
        );
    }
    for (name, document) in all_skills() {
        for phrase in ["whole suite", "full suite", "Start the whole test suite"] {
            assert!(
                !document.contains(phrase),
                "the {name} skill contains {phrase}"
            );
        }
    }
}

/// A task is built as one commit, and a return from review adds one on
/// top: the merge column squashes the branch onto the base.
///
/// A task is one responsibility: the orchestrator cuts it as one tracer.
/// So a branch divided into parts buys nothing and costs the review a
/// diff of half-built commits. No skill sends an agent to a slice or to
/// a small commit. The amend rule is the two committing skills' alone:
/// `coding`, whose answer to a review is a new commit, and `pr-babysit`,
/// whose pushed request an amend would rewrite under its readers.
#[test]
fn a_task_is_one_commit_and_nothing_amends_a_pushed_one() {
    for (name, document) in all_skills() {
        let document = unwrapped(document).to_lowercase();
        for divided in ["slice", "small commit"] {
            assert!(
                !document.contains(divided),
                "the {name} divides a task into a {divided}"
            );
        }
        if name == format!("{PR_BABYSIT_SKILL} skill") || name == "coding skill" {
            continue;
        }
        assert!(
            !document.contains("amend"),
            "the {name} repeats the rule about an amend"
        );
    }

    for (name, step) in [
        (
            "coding",
            "On a return from review, add a new commit on top. Never amend. The merge stage squashes.",
        ),
        (
            "coding",
            "Done when the diff is structure only. One commit holds every move.",
        ),
        (
            "pr-babysit",
            "Never amend a pushed commit outside the rebase of step 6.",
        ),
    ] {
        let document = unwrapped(default_skill_document(name).unwrap());
        assert!(
            document.contains(step),
            "the {name} skill does not say \"{step}\""
        );
    }
}

/// `conflict-resolution` says "pass the work, with the report" at its own
/// end, and the four other produce skills say "Send the report.": the agent
/// seat text owns the `complete_step` call and binds the report to the
/// column report (prompts-and-simplified-technical-english, "Call of the
/// conflict-resolution supplement"), and the `agent` supplement of
/// `conflict-resolution` holds its call. None of them restates a field of the
/// report, which the `complete_step` description alone defines.
#[test]
fn a_produce_skill_names_the_report_where_it_ends_a_stage() {
    for (name, ending) in [
        ("coding", "Send the report. End it with one line per"),
        ("conflict-resolution", "pass the work, with the report"),
        ("documentation", "Send the report."),
        ("research", "Send the report."),
        ("spec-writing", "Send the report."),
    ] {
        let document = unwrapped(default_skill_document(name).unwrap());
        assert!(
            document.contains(ending),
            "the {name} skill does not name the report where it ends"
        );
        assert!(
            !document.contains("Fifteen lines at most"),
            "the {name} skill restates the column report's own line cap"
        );
    }
    let agent = default_system_prompt(ariadne_core::Seat::Agent);
    assert!(agent.contains("Call `complete_step` when"));
}

/// `coding`, `documentation`, `research` and `spec-writing` name no
/// Ariadne word (skills-and-staffed-agents, "No Ariadne word in a shipped
/// skill"). Each Ariadne rule they held has an owner outside them: the agent
/// seat text owns the report call and the binding of the requester, the stage
/// and the report (prompts-and-simplified-technical-english, "Skills with no
/// supplement"). None of the four has a supplement, since none holds an Ariadne
/// rule of its own. `coding` keeps the four ticket sections and the report line
/// for each Criteria number in plain words.
#[test]
fn the_four_produce_skills_name_no_ariadne_word_and_have_no_supplement() {
    for name in ["coding", "documentation", "research", "spec-writing"] {
        assert_names_no_ariadne_word(name, default_skill_document(name).unwrap());
        for seat in [
            ariadne_core::Seat::Agent,
            ariadne_core::Seat::Reviewer,
            ariadne_core::Seat::Orchestrator,
            ariadne_core::Seat::Keeper,
        ] {
            assert_eq!(
                skill_supplement(name, seat),
                None,
                "{name} has a supplement"
            );
        }
    }
    let coding = unwrapped(default_skill_document("coding").unwrap());
    for section in ["Objective", "Criteria", "Interfaces", "Out of scope"] {
        assert!(
            coding.contains(section),
            "coding drops the {section} section"
        );
    }
}

/// `coding` reads the repository rules that govern each file it changes,
/// and changes the documents those rules bind to the code in the same
/// commit: a return from review most often named a breach of a written
/// rule, a test that sleeps or a spec left behind. Its refactoring is a
/// path of its own, and a fix never rides inside it.
#[test]
fn coding_reads_the_rules_of_each_file_and_keeps_a_refactor_apart() {
    let coding = unwrapped(default_skill_document("coding").unwrap());
    for phrase in [
        "Read the repository rules that govern each file you change",
        "Read the test rules before you write a test.",
        "In the same commit, change each document that a repository rule binds to your code.",
        "### Refactoring path",
        "write characterization tests",
        "Make one kind of change at a time",
        "Report a defect you find. Fix none inside the refactor.",
    ] {
        assert!(
            coding.contains(phrase),
            "the coding skill does not say \"{phrase}\""
        );
    }
}

/// The coding paths select proof before implementation and cover the whole claim.
#[test]
fn coding_routes_changes_and_proves_each_claim() {
    let coding = unwrapped(default_skill_document("coding").unwrap());
    for phrase in [
        "Build the task, prove each change by its type, and commit once under the repository rules.",
        "Use `documentation` for a prose-only task.",
        "Classify each change as behavior, structure or prose.",
        "For structure, follow the refactoring path in place of steps 5 and 6.",
        "For prose, inspect the diff and run the relevant existing checks.",
        "Skip steps 5 and 6 for prose.",
        "Report a contradiction to the requester.",
        "Send both readings and your pick. Continue with your pick.",
        "the area spec where the repository keeps one.",
        "Examples include a spec, manual or index where the repository keeps them.",
        "Run each test file you touched whole.",
        "Take them from the repository's rules.",
        "Where its rules name none, run the tests of the files you changed and the push hook's checks.",
        "A criterion with no proof is not done, on every path. Fix it, or report the blocker to the requester. Never pass it as an open concern.",
        "Where a document cites a test as proof, read that test. Confirm that it exists and asserts the claim.",
        "On a return from review, fix each finding. Search the code, the tests and the documents for its pattern. Fix each other instance in the task scope. Report excluded instances to the requester.",
        "Done when no instance in the task scope remains and excluded instances are reported.",
        "Take expected values from an independent source. Never recompute the answer in the assertion.",
        "Assert through public interfaces. Avoid assertions on internals that can change while behavior holds.",
        "Make assertions fail when any required part of the named claim breaks.",
    ] {
        assert!(
            coding.contains(phrase),
            "the coding skill does not say \"{phrase}\""
        );
    }
    let steps = coding
        .split_once("## Steps")
        .unwrap()
        .1
        .split("### Refactoring path")
        .next()
        .unwrap();
    assert!(
        steps.find("Classify each change").unwrap()
            < steps.find("write a failing test first").unwrap()
    );
    assert!(steps.contains("Write the simplest code that meets the criteria."));
    // The gate sits in the report step, which the structure and prose paths
    // do not skip.
    assert!(
        steps.find("Send the report.").unwrap() < steps.find("A criterion with no proof").unwrap()
    );
    let tests = coding
        .split_once("### Tests")
        .unwrap()
        .1
        .split("## Never")
        .next()
        .unwrap();
    assert!(!tests.contains("Write the simplest code"));
}

/// `documentation`, `research` and `spec-writing` each send neighboring
/// work to a sibling by name. `documentation` reads the rules and software,
/// runs examples and page checks, links the page and commits once.
/// `research` cites a source for every fact and names what it did not check
/// and what would change its recommendation. It posts the full report to the
/// orchestrator. `spec-writing` gives each requirement a case that a test can
/// check, and commits the spec once with no question of agreement: its code
/// does not exist yet, so a task that changes code and spec together is
/// `coding`'s, and the exclusion names it.
#[test]
fn each_writing_skill_names_its_sibling_and_its_own_proof() {
    for (name, sibling) in [
        ("documentation", "`spec-writing`"),
        ("documentation", "`coding`"),
        ("documentation", "`research`"),
        ("research", "`spec-writing`"),
        ("spec-writing", "`documentation`"),
        ("spec-writing", "`coding`"),
    ] {
        let document = unwrapped(default_skill_document(name).unwrap());
        let exclusions = document
            .split_once("## When not to use")
            .unwrap()
            .1
            .split("## Steps")
            .next()
            .unwrap();
        assert!(
            exclusions.contains(sibling),
            "the {name} skill does not name {sibling} where it is not used"
        );
    }
    for (name, phrase) in [
        ("documentation", "Read the rules of the page's area"),
        ("documentation", "Read what the software does."),
        ("documentation", "Run each example yourself."),
        (
            "documentation",
            "Link the page where the reader looks for it",
        ),
        (
            "documentation",
            "Run the checks the repository names for the page, such as its link check.",
        ),
        (
            "documentation",
            "Commit once, under the repository's commit rules.",
        ),
        ("research", "Cite the source of every fact"),
        ("research", "what you did not check"),
        ("research", "what would change the recommendation"),
        (
            "research",
            "Done when the research report has all six parts.",
        ),
        (
            "research",
            "Send the full research report to the requester.",
        ),
        (
            "research",
            "Done when the requester has the full research report.",
        ),
        (
            "spec-writing",
            "Give each requirement a case that a test can check.",
        ),
        ("spec-writing", "The coding task writes its test."),
        (
            "spec-writing",
            "Commit the spec once, under the repository's commit rules. Ask nobody to agree to it first.",
        ),
        (
            "spec-writing",
            "Use when a task needs a spec before its code exists.",
        ),
    ] {
        let document = unwrapped(default_skill_document(name).unwrap());
        assert!(
            document.contains(phrase),
            "the {name} skill does not say \"{phrase}\""
        );
    }
}

/// `openspec` names each part of a change, and says that `tasks.md` is the
/// work list and when an item of it is done. It says how to start in a
/// repository with no folder, to validate before a pass, and what a close is
/// (specification-tools, "The openspec skill", "Initialization of a
/// repository", "Validation before a pass", "Close of a specification").
#[test]
fn the_openspec_skill_names_each_part_of_a_change() {
    let skill = unwrapped(default_skill_document("openspec").unwrap());
    for rule in [
        "`proposal.md`, the proposal",
        "the deltas: the requirements that the change adds, modifies, removes or renames",
        "`design.md`, the design",
        "Write it only where the change needs one.",
        "`tasks.md`, the work list",
        "An item is done when it is `- [x]` in `tasks.md`.",
        "run `<openspec> init . --tools none` on the branch of the task. Ask nobody about it.",
        "Commit the result with the specification.",
        "Where the folder exists, initialize nothing.",
        "run `<openspec> validate <name> --strict`",
        "A writer corrects each refusal and runs it again, before the commit.",
        "Name the command and its result in the report.",
        "To close, read the work list first. Where an item is `- [ ]`, archive nothing",
        "Where each item is `- [x]`, run `<openspec> archive <name> --yes`.",
        "Then run `<openspec> validate --all --strict`.",
    ] {
        assert!(skill.contains(rule), "the openspec skill and \"{rule}\"");
    }
    assert_names_no_ariadne_word("openspec", default_skill_document("openspec").unwrap());
    assert_eq!(
        default_skill_scope("openspec"),
        Some(ariadne_core::SkillScope::Specification)
    );
}

/// The version is the supplement's alone (specification-tools, "Pinned
/// OpenSpec"): the skill has no version and no package to put one on.
#[test]
fn the_openspec_skill_names_no_version() {
    let skill = default_skill_document("openspec").unwrap();
    let version = skill.split(|c: char| !(c.is_ascii_digit() || c == '.'));
    for part in version {
        let numbers = part.split('.').filter(|n| !n.is_empty()).count();
        assert!(numbers < 2, "the openspec skill names the version {part}");
    }
    assert!(!skill.contains("npx"), "{skill}");
    assert!(!skill.contains("@fission-ai"), "{skill}");
}

/// A command of the repository's own wins over the pinned one, for each call
/// (specification-tools, "Command of the repository").
#[test]
fn a_command_of_the_repository_wins() {
    let skill = unwrapped(default_skill_document("openspec").unwrap());
    assert!(
        skill.contains(
            "Where the rules of the repository name one, such as a script, use that command \
             for each call. Else use the pinned command."
        ),
        "{skill}"
    );
}

/// Step 3 asks one open point in each call, and goes on until no point is
/// open: only then does the agent write. It names the five parts of a
/// question, and a "yes" accepts the recommendation, so the user can agree in
/// one word. The parts go in the question tool of the client, which draws a
/// card (skills-and-staffed-agents, "Question rules of spec-writing", "Form of
/// a question in spec-writing"). Each excuse that `orchestration` answered
/// moved here with the rules.
#[test]
fn spec_writing_asks_with_the_tool_of_its_client() {
    let text = unwrapped(default_skill_document("spec-writing").unwrap());
    let (asks, writes) = text.split_once("4. Write the scope.").expect("step 4");
    for rule in [
        "Ask the user every open point, one question at a time.",
        "Ask only where the answer changes what gets built.",
        "Ask each question with the question tool, not in turn text.",
        "Ask one question in each call of the tool.",
        "The answer of the tool is the tool result.",
        "Read the answer and go on in the same turn.",
        "Ask the next question after the answer.",
        "Put no second question in the context or in the options.",
        "A title with its position, for example \"Question 2 of 3: <topic>\".",
        "Context: the facts the user needs to answer, in the user's terms.",
        "Options: two or more. Label each one and state its consequence.",
        "A recommendation, with one reason.",
        "One direct question, at the end. Word it so a \"yes\" accepts the recommendation.",
        "Put the title, the context and the direct question in the question text.",
        "Give each option its consequence.",
        "Put the recommended option first. End its label with \"(Recommended)\", and give the reason in its description.",
        "Ask nothing a stage settles, such as review or landing.",
        "Ask no question about the tasks, the models, the tracer size or the dependencies.",
        "Ask no approval question.",
        "An answer can open a new point. Ask that point too. Start step 4 only when no point is open.",
        "Done when no point is open.",
        "The stages of the task are settled: do not ask for them.",
    ] {
        assert!(asks.contains(rule), "the steps before the spec: \"{rule}\"");
    }
    for gone in ["then stop", "wait for the answer", "end the turn"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    for rule in [
        "A turn can start while a question is open. Handle its cause. Then ask the same question again.",
        "\"The task is clear enough.\" -> Ask;",
        "\"Two short questions fit in one call.\" -> Ask one; the user answers each one with its full context.",
        "\"The user agrees with this spec.\" -> The user approves it after the review.",
        "\"I must ask if the spec is good.\" -> Commit it and pass the work; the user answers after the review.",
    ] {
        assert!(
            writes.contains(rule),
            "the spec-writing skill and \"{rule}\""
        );
    }
}

/// The spec is written with the tool of the repository, and its work list is
/// what the subtasks split: items in the order of their dependencies, each with
/// its proof, and no requirement with no item (skills-and-staffed-agents,
/// "Work list of spec-writing", "Spec format of the repository").
#[test]
fn spec_writing_groups_the_work_list() {
    let text = unwrapped(default_skill_document("spec-writing").unwrap());
    for rule in [
        "Write with the specification tool of the repository.",
        "The skill of that tool gives the format and the commands. Where it differs from this skill, it wins.",
        "Put its items in the order of their dependencies.",
        "Make each item small enough for one session.",
        "Name the test or the command that proves it. Leave each item open.",
        "Done when each requirement is built by one item or more, and each item names its proof.",
        "Validate the spec with its tool. Correct each refusal.",
    ] {
        assert!(text.contains(rule), "the spec-writing skill and \"{rule}\"");
    }
}

/// A spec that comes back keeps what the user agreed to, and the same agent
/// can land the whole task at the end, where it changes no requirement
/// (skills-and-staffed-agents, "Return in spec-writing"; planning-a-goal, "Last
/// landing by the agent of specify").
#[test]
fn spec_writing_repairs_only_what_a_return_names() {
    let text = unwrapped(default_skill_document("spec-writing").unwrap());
    for rule in [
        "Keep the agreed text and each edit of the user.",
        "Repair only what the return names and what an edit broke.",
        "Where the return opens a point that the user must decide, follow step 3.",
        "Add one commit.",
        "List each change with its reason in the report.",
        "You can also hold the stage that lands the whole task. Follow `merge` or `pr-babysit` there, the one that you hold. Change no requirement at that stage.",
    ] {
        assert!(text.contains(rule), "the spec-writing skill and \"{rule}\"");
    }
}

/// An agent of a subtask builds the items of its ticket and marks them in the
/// commit that builds them. The requirements are approved, so a wrong one goes
/// to the requester (skills-and-staffed-agents, "Specification in coding").
#[test]
fn coding_marks_its_items_of_the_work_list() {
    let text = unwrapped(default_skill_document("coding").unwrap());
    for rule in [
        "Where the ticket names a specification, follow `The specification of the ticket`.",
        "### The specification of the ticket",
        "Build the items of the work list that the ticket names, and no other item.",
        "Mark each finished item as done in the work list, in the commit that builds it.",
        "Change no requirement of it, also in step 7.",
        "Where one is wrong or cannot be built, send the defect to the requester.",
    ] {
        assert!(text.contains(rule), "the coding skill and \"{rule}\"");
    }
}
