use super::*;

/// The first fault of `text`: its line and its words.
fn refusal(text: &str) -> (usize, String) {
    match parse(text) {
        Ok(_) => panic!("accepted:\n{text}"),
        Err(e) => (e.line, e.message),
    }
}

/// The step at `at` of a list, which is no include.
fn step(entries: &[WorkflowEntry], at: usize) -> &WorkflowStep {
    match &entries[at] {
        WorkflowEntry::Step(step) => step,
        WorkflowEntry::Include(include) => panic!("an include of {}", include.workflow),
    }
}

fn parsed(text: &str) -> Workflow {
    parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// A document named `x` whose `steps` are `steps`, which start on line 3.
fn with_steps(steps: &str) -> String {
    format!("name: x\nsteps:\n{steps}")
}

/// The three facts that the format needs from its YAML parser.
#[test]
fn the_parser_gives_lines_doubled_keys_and_source_text() {
    let root = yaml::read("# one\na: 2026\n\nb:\n  - no\n  - 0x10\nc: 1_000\n").unwrap();
    let Value::Map(entries) = root.value else {
        panic!("a mapping");
    };
    let lines: Vec<(usize, &str)> = entries.iter().map(|e| (e.line, e.key.as_str())).collect();
    assert_eq!(lines, [(2, "a"), (4, "b"), (7, "c")]);
    let plain = |node: &Node| match &node.value {
        Value::Text(text) => (node.line, text.clone()),
        _ => panic!("a scalar"),
    };
    assert_eq!(plain(&entries[0].value), (2, "2026".into()));
    let Value::List(items) = &entries[1].value.value else {
        panic!("a list");
    };
    assert_eq!(plain(&items[0]), (5, "no".into()));
    assert_eq!(plain(&items[1]), (6, "0x10".into()));
    assert_eq!(plain(&entries[2].value), (7, "1_000".into()));

    let doubled = yaml::read("a: 1\nb:\n  c: 1\n  d: 2\n  c: 3\n")
        .err()
        .unwrap();
    assert_eq!(doubled.line, 5);
}

#[test]
fn a_document_parses_to_its_steps() {
    let workflow = parsed(
        "# A comment has no effect.
name: develop-land
description: For a small change.
steps:
  - id: develop
    title: Develop
    description: Build the task on its branch and commit it.
    skills: [coding, documentation]
    ranks: [fast, balanced]
    gate: committed
  - id: land
    skills:
      - merge
    session: develop
    gate: request-merged
",
    );
    assert_eq!(workflow.name, "develop-land");
    assert_eq!(workflow.description.as_deref(), Some("For a small change."));
    assert_eq!(workflow.steps.len(), 2);
    let develop = step(&workflow.steps, 0);
    assert_eq!(develop.id, "develop");
    assert_eq!(develop.title, "Develop");
    assert_eq!(
        develop.description,
        "Build the task on its branch and commit it."
    );
    assert_eq!(develop.skills, ["coding", "documentation"]);
    assert_eq!(develop.ranks, [ModelRank::Fast, ModelRank::Balanced]);
    assert_eq!(develop.session, None);
    assert_eq!(develop.gates, [StepGate::Committed]);

    let land = step(&workflow.steps, 1);
    assert_eq!(land.title, "land", "the id stands in for a title");
    assert_eq!(land.description, "");
    assert_eq!(land.skills, ["merge"]);
    assert_eq!(land.ranks, []);
    assert_eq!(land.session.as_deref(), Some("develop"));
    assert_eq!(land.gates, [StepGate::RequestMerged]);

    let bare = parsed("name: x\nsteps:\n  - id: a\n    skills: []\n");
    assert_eq!(bare.description, None);
    assert!(step(&bare.steps, 0).skills.is_empty());
}

#[test]
fn each_scalar_is_text() {
    for (value, text) in [
        ("2026", "2026"),
        ("no", "no"),
        ("~", "~"),
        ("0x10", "0x10"),
        ("\"two  words\"", "two words"),
        ("' at the ends '", "at the ends"),
    ] {
        let workflow = parsed(&with_steps(&format!("  - id: a\n    title: {value}\n")));
        assert_eq!(step(&workflow.steps, 0).title, text, "{value}");
    }
}

#[test]
fn a_folded_description_is_one_line() {
    for block in [">", "|", ">-", "|+"] {
        let workflow = parsed(&format!(
            "name: x
description: {block}
  For a
  small change.
steps:
  - id: a
    description: {block}
      Build the   task
      on its branch.

    gate: committed
"
        ));
        assert_eq!(
            workflow.description.as_deref(),
            Some("For a small change."),
            "{block}"
        );
        let a = step(&workflow.steps, 0);
        assert_eq!(a.description, "Build the task on its branch.", "{block}");
        assert_eq!(a.gates, [StepGate::Committed], "{block}");
    }
}

#[test]
fn each_form_of_a_step_parses() {
    let workflow = parsed(
        "name: release
steps:
  - id: plan
    subflow:
      - id: develop
        gate: committed
      - include: finish
  - id: check
    title: Check
    parallel:
      - id: review-code
        title: Review code
        description: Judge the change.
        skills: [code-review]
        ranks: [balanced]
      - id: review-security
  - include: develop-review-land
  - id: done
    gate: [committed, approved]
",
    );
    assert_eq!(workflow.steps.len(), 4);
    let plan = step(&workflow.steps, 0);
    assert!(plan.members.is_empty());
    let subflow = plan.subflow.as_deref().unwrap();
    assert_eq!(step(subflow, 0).id, "develop");
    assert!(matches!(&subflow[1], WorkflowEntry::Include(i) if i.workflow == "finish"));

    let check = step(&workflow.steps, 1);
    assert!(check.subflow.is_none());
    let [code, security] = &check.members[..] else {
        panic!("two members: {:?}", check.members);
    };
    assert_eq!(
        (code.id.as_str(), code.title.as_str()),
        ("review-code", "Review code")
    );
    assert_eq!(code.description, "Judge the change.");
    assert_eq!(code.skills, ["code-review"]);
    assert_eq!(code.ranks, [ModelRank::Balanced]);
    assert_eq!(security.title, "review-security");

    assert!(matches!(
        &workflow.steps[2],
        WorkflowEntry::Include(i) if i.workflow == "develop-review-land"
    ));
    let done = step(&workflow.steps, 3);
    assert!(done.subflow.is_none() && done.members.is_empty());
}

/// One case for each row of the refusal table of the change that needs no
/// catalog, with the line that the table says.
#[test]
fn each_refusal_names_its_line() {
    let a = "  - id: a\n"; // line 3
    let cases: &[(&str, String, usize)] = &[
        (
            "no YAML",
            "name: x\nsteps:\n  - id: a\n    title: b: c\n".into(),
            4,
        ),
        ("the text form", "\n\nworkflow x\n  a[A]\n".into(), 3),
        (
            "two documents",
            "name: x\nsteps:\n  - id: a\n---\nname: y\n".into(),
            4,
        ),
        ("no mapping", "\n- a\n".into(), 2),
        ("an empty text", String::new(), 1),
        ("no name", "steps:\n  - id: a\n".into(), 1),
        ("no steps", "\nname: x\n".into(), 2),
        (
            "another top key",
            "name: x\nversion: 1\nsteps:\n  - id: a\n".into(),
            2,
        ),
        (
            "an anchor",
            with_steps("  - id: a\n  - &b\n    id: b\n  - *b\n"),
            4,
        ),
        ("an alias", with_steps("  - id: a\n    title: *b\n"), 4),
        ("a tag", with_steps("  - id: a\n    title: !!str 2026\n"), 4),
        (
            "a doubled key",
            with_steps("  - id: a\n    skills: [b]\n    skills: [c]\n"),
            5,
        ),
        (
            "a doubled top key",
            "name: x\nname: x\nsteps:\n  - id: a\n".into(),
            2,
        ),
        (
            "a scalar for a list",
            with_steps("  - id: a\n    skills: coding, x\n"),
            4,
        ),
        (
            "a list for a text",
            with_steps("  - id: a\n    title:\n      - b\n"),
            4,
        ),
        (
            "a list for a session",
            with_steps("  - id: a\n  - id: b\n    session: [a]\n"),
            5,
        ),
        (
            "a map for a text",
            with_steps("  - id: a\n    title:\n      b: c\n"),
            4,
        ),
        (
            "a map in a list",
            with_steps("  - id: a\n    skills: [{b: c}]\n"),
            4,
        ),
        (
            "no value",
            with_steps("  - id: a\n    description:\n    gate: pushed\n"),
            4,
        ),
        (
            "no value of a list",
            with_steps("  - id: a\n    skills:\n"),
            4,
        ),
        (
            "an empty text value",
            with_steps("  - id: a\n    title: \"\"\n"),
            4,
        ),
        (
            "a name with capitals",
            "name: Develop Review\nsteps:\n  - id: a\n".into(),
            1,
        ),
        ("no step", "name: x\nsteps: []\n".into(), 2),
        (
            "an entry with no mapping",
            with_steps("  - id: a\n  - develop\n"),
            4,
        ),
        (
            "an entry with no id",
            with_steps("  - id: a\n  - title: B\n"),
            4,
        ),
        (
            "an unknown key",
            with_steps("  - id: a\n    on-fail: a\n"),
            4,
        ),
        (
            "the singular rank",
            with_steps("  - id: a\n    rank: fast\n"),
            4,
        ),
        ("a kind", with_steps("  - id: a\n    kind: parallel\n"), 4),
        ("an id with a space", with_steps("  - id: code review\n"), 3),
        (
            "an id two times",
            with_steps("  - id: a\n  - title: A\n    id: a\n"),
            5,
        ),
        (
            "a member with the id of a step",
            with_steps("  - id: a\n  - id: b\n    parallel:\n      - id: c\n      - id: a\n"),
            7,
        ),
        (
            "a parallel step first",
            with_steps("  - id: a\n    parallel:\n      - id: b\n      - id: c\n"),
            3,
        ),
        (
            "a parallel step first in a subflow",
            with_steps(
                "  - id: a\n    subflow:\n      - id: b\n        parallel: [{id: c}, {id: d}]\n",
            ),
            5,
        ),
        (
            "a gate on a parallel step",
            with_steps(
                "  - id: a\n  - id: b\n    gate: pushed\n    parallel: [{id: c}, {id: d}]\n",
            ),
            5,
        ),
        (
            "a subflow on a parallel step",
            with_steps(
                "  - id: a\n  - id: b\n    parallel: [{id: c}, {id: d}]\n    subflow: [{id: e}]\n",
            ),
            6,
        ),
        (
            "a gate on a member",
            with_steps(
                "  - id: a\n  - id: b\n    parallel:\n      - id: c\n        gate: pushed\n      - id: d\n",
            ),
            7,
        ),
        (
            "an include in a parallel step",
            with_steps("  - id: a\n  - id: b\n    parallel:\n      - id: c\n      - include: d\n"),
            7,
        ),
        (
            "another key on an include",
            with_steps("  - include: y\n    id: a\n"),
            4,
        ),
        (
            "an include as the second key",
            with_steps("  - id: a\n    include: y\n"),
            4,
        ),
        (
            "a landing gate on a fan-out step",
            with_steps("  - id: a\n    gate: landed\n    subflow:\n      - id: b\n"),
            4,
        ),
        (
            "an empty ranks list",
            with_steps("  - id: a\n    ranks: []\n"),
            4,
        ),
        (
            "a rank two times",
            with_steps("  - id: a\n    ranks: [fast, fast]\n"),
            4,
        ),
        (
            "no rank",
            with_steps("  - id: a\n    ranks:\n      - quick\n"),
            4,
        ),
        (
            "ranks and then a session",
            with_steps("  - id: a\n  - id: b\n    ranks: [fast]\n    session: a\n"),
            6,
        ),
        (
            "a session and then ranks",
            with_steps("  - id: a\n  - id: b\n    session: a\n    ranks: [fast]\n"),
            6,
        ),
        ("no gate", with_steps("  - id: a\n    gate: reviewed\n"), 4),
        (
            "an empty gate list",
            with_steps("  - id: a\n    gate: []\n"),
            4,
        ),
        (
            "two gates",
            with_steps("  - id: a\n    gate: [committed, pushed]\n"),
            4,
        ),
        (
            "a session below",
            with_steps("  - id: a\n    session: b\n  - id: b\n"),
            4,
        ),
        (
            "its own session",
            with_steps("  - id: a\n    session: a\n"),
            4,
        ),
        (
            "a session of a session",
            with_steps("  - id: a\n  - id: b\n    session: a\n  - id: c\n    session: b\n"),
            7,
        ),
        (
            "a session of a parallel step",
            with_steps(
                "  - id: a\n  - id: b\n    parallel: [{id: c}, {id: d}]\n  - id: e\n    session: b\n",
            ),
            7,
        ),
        (
            "a session of a member",
            with_steps(
                "  - id: a\n  - id: b\n    parallel: [{id: c}, {id: d}]\n  - id: e\n    session: c\n",
            ),
            7,
        ),
        (
            "an empty subflow",
            with_steps("  - id: a\n    subflow: []\n"),
            4,
        ),
        (
            "one member",
            with_steps("  - id: a\n  - id: b\n    parallel:\n      - id: c\n"),
            4,
        ),
        (
            "a member with no mapping",
            with_steps("  - id: a\n  - id: b\n    parallel:\n      - id: c\n      - d\n"),
            7,
        ),
    ];
    for (what, text, line) in cases {
        let (at, message) = refusal(text);
        assert_eq!(at, *line, "{what}: {message}\n{text}");
        assert!(!message.is_empty() && !message.contains('\n'), "{what}");
    }
    parsed(&with_steps(a));
}

#[test]
fn the_text_form_is_refused_with_the_words_to_write_yaml_and_to_update_a_sender() {
    let (line, message) = refusal("workflow develop-review-merge\n  a[A]\n");
    assert_eq!(line, 1);
    assert!(message.contains("a workflow document is YAML"), "{message}");
    assert!(message.contains("update that daemon"), "{message}");
}

#[test]
fn a_gate_list_takes_approved_beside_committed_or_pushed() {
    use StepGate::*;
    let gates = |gate: &str| {
        let text = with_steps(&format!("  - id: a\n    gate: {gate}\n"));
        parse(&text).map(|workflow| step(&workflow.steps, 0).gates.clone())
    };
    for (word, gate) in [
        ("committed", Committed),
        ("pushed", Pushed),
        ("merged", Merged),
        ("request-merged", RequestMerged),
        ("landed", Landed),
        ("approved", Approved),
    ] {
        assert_eq!(gates(word).unwrap(), [gate], "{word}");
        assert_eq!(gates(&format!("[{word}]")).unwrap(), [gate], "{word}");
    }
    for (list, both) in [
        ("[committed, approved]", [Committed, Approved]),
        ("[approved, committed]", [Approved, Committed]),
        ("[pushed, approved]", [Pushed, Approved]),
        ("[approved, pushed]", [Approved, Pushed]),
    ] {
        assert_eq!(gates(list).unwrap(), both, "{list}");
    }
    for list in [
        "[landed, approved]",
        "[merged, approved]",
        "[approved, request-merged]",
        "[committed, pushed]",
        "[approved, approved]",
        "[committed, pushed, approved]",
    ] {
        assert_eq!(gates(list).unwrap_err().line, 4, "{list}");
    }
    assert_eq!(
        RequestMerged.as_str(),
        "request_merged",
        "the wire spelling"
    );
}

#[test]
fn a_subflow_and_the_top_list_share_an_id() {
    let workflow = parsed(&with_steps(
        "  - id: develop
    subflow:
      - id: develop
      - id: land
        session: develop
  - id: land
",
    ));
    let subflow = step(&workflow.steps, 0).subflow.as_deref().unwrap();
    assert_eq!(step(subflow, 1).id, step(&workflow.steps, 1).id);
}

#[test]
fn a_session_names_a_step_of_its_own_list() {
    let text = |session: &str| {
        with_steps(&format!(
            "  - id: specify
  - id: plan
    subflow:
      - id: develop
      - id: land
        session: {session}
"
        ))
    };
    parsed(&text("develop"));
    assert_eq!(refusal(&text("specify")).0, 8);
    let outer = with_steps(
        "  - id: plan\n    subflow:\n      - id: develop\n  - id: land\n    session: develop\n",
    );
    assert_eq!(refusal(&outer).0, 7);
}

fn catalog(documents: &[(&str, &str)]) -> WorkflowCatalog {
    let mut catalog = WorkflowCatalog::default();
    for (name, steps) in documents {
        catalog.insert(name, &format!("name: {name}\nsteps:\n{steps}"));
    }
    catalog
}

const FINISH: (&str, &str) = (
    "finish",
    "  - id: develop\n  - id: land\n    session: develop\n",
);

#[test]
fn an_include_expands_to_the_steps_of_its_workflow() {
    let catalog = catalog(&[FINISH, ("middle", "  - id: prepare\n  - include: finish\n")]);
    let workflow = parsed(&with_steps(
        "  - id: plan
    subflow:
      - include: finish
  - include: middle
  - id: deploy
    session: develop
",
    ));
    let steps = catalog.expand(&workflow).unwrap();
    let ids: Vec<&str> = steps.iter().map(|step| step.id.as_str()).collect();
    assert_eq!(ids, ["plan", "prepare", "develop", "land", "deploy"]);
    assert_eq!(steps[3].session.as_deref(), Some("develop"));
    let subflow = steps[0].subflow.as_deref().unwrap();
    assert_eq!(step(subflow, 0).id, "develop");
    assert_eq!(subflow.len(), 2);
}

#[test]
fn each_refusal_of_an_include_names_its_line() {
    let mut catalog = catalog(&[
        FINISH,
        ("first", "  - include: x\n"),
        (
            "check",
            "  - id: a\n  - id: b\n    parallel: [{id: c}, {id: d}]\n",
        ),
    ]);
    catalog.insert("broken", "workflow broken\n  a[A]\n");
    for (what, steps, line) in [
        ("an unknown name", "  - id: a\n  - include: nope\n", 4),
        ("an unreadable one", "  - id: a\n  - include: broken\n", 4),
        ("itself", "  - id: a\n  - include: x\n", 4),
        (
            "itself in a subflow",
            "  - id: a\n    subflow:\n      - include: x\n",
            5,
        ),
        ("a cycle of two", "  - id: a\n  - include: first\n", 4),
        (
            "an id of the list",
            "  - id: develop\n  - include: finish\n",
            4,
        ),
        ("an id below", "  - include: finish\n  - id: land\n", 4),
        ("a member of the list", "  - id: c\n  - include: check\n", 4),
        ("two times", "  - include: finish\n  - include: finish\n", 4),
        (
            "a session that no step has",
            "  - include: finish\n  - id: a\n    session: nope\n",
            5,
        ),
        (
            "a session of an included session",
            "  - include: finish\n  - id: a\n    session: land\n",
            5,
        ),
    ] {
        let workflow = parsed(&with_steps(steps));
        let refused = catalog.expand(&workflow).expect_err(what);
        assert_eq!(refused.line, line, "{what}: {refused}");
    }
}

#[test]
fn a_change_of_an_included_workflow_names_the_workflow_that_it_breaks() {
    let mut catalog = catalog(&[
        FINISH,
        ("middle", "  - include: finish\n"),
        ("ship", "  - id: prepare\n  - include: middle\n"),
    ]);
    assert!(catalog.broken_by("finish").is_none());
    assert_eq!(catalog.including("finish"), Some("middle"));
    assert_eq!(catalog.including("ship"), None);

    catalog.insert("finish", "name: finish\nsteps:\n  - id: prepare\n");
    let (broken, _) = catalog.broken_by("finish").unwrap();
    assert_eq!(broken, "ship");
}

/// The documents that an earlier release shipped, and one with each part and
/// each text that YAML would read in another way.
const TEXT_FORMS: &[&str] = &[
    "workflow develop-review-merge
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier, flagship
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    skills: code-review
    ranks: balanced, frontier, flagship
  merge[Merge]
    Land the task on the base branch.
    skills: merge
    session: develop
    gate: merged
",
    "workflow develop-review-pr
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    skills: code-review
    ranks: balanced, frontier
  pr[Pull request]
    Keep the task's request until it merges or closes.
    skills: pr-babysit
    ranks: balanced, frontier
    gate: request-merged
",
    "

workflow   ship-docs
write[ Write  the page ]
  Write it  well.
  rank: fast
  skills: documentation, coding,
  ranks: fast, balanced
  gate: pushed
spaces[   ]
bare[Bare]
  skills:
review[Review: code and tests]
  It is # no comment.
  - and no list
  session: write
quote[\"Quoted\" \\ text]
  \"quoted\" at the start
anchor[&a and *b]
  !tag at the start
flow[[x], {y}]
  % at the start
  @ and `
yes[no]
  ~
number[2026]
  '
bell[a\u{7}b]
  ends with a colon:
",
];

/// Conversion keeps each part: the converted document parses to what the old
/// reader gave, after the white-space rule of a YAML value.
#[test]
fn a_converted_document_parses_to_the_columns_of_the_text_form() {
    for text in TEXT_FORMS {
        let old = text_form::read(text).unwrap_or_else(|| panic!("not read:\n{text}"));
        let yaml = convert(text).unwrap();
        let new = parsed(&yaml);
        assert_eq!(new.name, old.name);
        assert_eq!(new.description, None);
        assert_eq!(new.steps.len(), old.columns.len(), "{yaml}");
        for (at, column) in old.columns.iter().enumerate() {
            let step = step(&new.steps, at);
            assert_eq!(step.id, column.id);
            let title = match one_line(&column.title) {
                blank if blank.is_empty() => column.id.clone(),
                title => title,
            };
            assert_eq!(step.title, title, "{yaml}");
            assert_eq!(step.description, one_line(&column.description.join(" ")));
            assert_eq!(step.skills, column.skills.clone().unwrap_or_default());
            assert_eq!(step.ranks, column.ranks.clone().unwrap_or_default());
            assert_eq!(step.session, column.session);
            assert_eq!(step.gates, Vec::from_iter(column.gate));
            assert!(step.subflow.is_none() && step.members.is_empty());
        }
        assert!(convert(&yaml).is_none(), "a converted document stays");
    }
}

#[test]
fn a_converted_document_reads_as_a_person_writes_it() {
    let text = "workflow ship-docs\n  write[Write the page]\n    Write it.\n    And check it.\n    skills: documentation, coding\n    ranks: fast\n  land[Land: now]\n    session: write\n    gate: request-merged\n";
    assert_eq!(
        convert(text).unwrap(),
        "name: ship-docs
steps:
  - id: write
    title: Write the page
    description: Write it. And check it.
    skills: [documentation, coding]
    ranks: [fast]
  - id: land
    title: \"Land: now\"
    session: write
    gate: request-merged
"
    );
}

/// The old rules decide what the conversion reads, so a document that they
/// refused stays as it is.
#[test]
fn the_conversion_leaves_a_document_that_the_old_rules_refuse() {
    for text in [
        "",
        "a[A]\n",
        "workflow x\n",
        "workflow X\n a[A]\n",
        "workflow x\n text\n a[A]\n",
        "workflow x\n a[A]\n a[B]\n",
        "workflow x\n A[A]\n",
        "workflow x\n a[A]\n gate: landed\n",
        "workflow x\n a[A]\n gate: merged\n gate: merged\n",
        "workflow x\n a[A]\n ranks:\n",
        "workflow x\n a[A]\n ranks: fast, fast\n",
        "workflow x\n a[A]\n session: a\n",
        "workflow x\n a[A]\n b[B]\n session: a\n ranks: fast\n",
        "workflow x\n a[A]\n b[B]\n ranks: fast\n session: a\n",
        "workflow x\n a[A]\n b[B]\n session: a\n c[C]\n session: b\n",
        "name: x\nsteps:\n  - id: a\n",
    ] {
        assert!(convert(text).is_none(), "{text}");
    }
}

#[test]
fn a_renamed_skill_changes_its_lists_alone() {
    let document = "name: x # ñ skills: [old]
steps:
  - id: a
    description: 'skills: old'
    skills: [old, kept, new] # why
    subflow:
      - id: b
        skills:
        - kept
        - old
        gate: committed
      - {id: c, skills: [old]}
  - id: d
    skills: [kept]
";
    let rename = |name: &str| match name {
        "old" => "new".to_string(),
        name => name.to_string(),
    };
    let renamed = rename_skills(document, rename).unwrap();
    assert_eq!(
        renamed,
        "name: x # ñ skills: [old]
steps:
  - id: a
    description: 'skills: old'
    skills: [new, kept] # why
    subflow:
      - id: b
        skills: [kept, new]
        gate: committed
      - {id: c, skills: [new]}
  - id: d
    skills: [kept]
"
    );
    assert!(parse(&renamed).is_ok());
    assert_eq!(rename_skills(&renamed, rename), None);
    assert_eq!(rename_skills("a: [old", rename), None);
}
