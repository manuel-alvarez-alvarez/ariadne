//! The prompts an agent is launched with are Ariadne's own templates.
//!
//! One thing has to hold: the built-in template of the kind is what the
//! session gets, with nothing of the database between the two — a profile
//! carries a system prompt and no lifecycle text at all.
//!
//! And what assembly comes to is pinned here too: the placeholders of the
//! orchestrator's briefing, a column's first briefing, a return to a column
//! and a nudge are filled in by hand and compared with what the daemon
//! produced, so a change to the assembler shows up as a diff rather than as
//! an agent quietly briefed with something else.
//!
//! The agent is the harness's stub. The orchestrator's briefing is read back
//! from its launch file — what the agent was told at its launch — and a
//! column's from the prompts the scheduler hands it, since a column's agent is
//! launched bare and briefed afterwards. `git` is real: starting a column's
//! agent creates the task's worktree.

use crate::common;

use crate::common::{sh, test_pin};
use ariadne_core::{GoalStatus, PromptKind, Seat};
use ariadne_daemon::scheduler::QUIET_NUDGE_SECS;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::defaults::default_prompt_text;
use ariadne_store::{NewGoal, NewTask, NewTaskAgent, NewWorkflow};
use serde_json::json;

use common::{Cast, Harness, RUNS_OUT, TIMEOUT, eventually, harness};

/// A task ready for its first column's agent to be started, in a real repo,
/// on a goal under way.
async fn seeded(h: &Harness) -> Cast {
    h.git_repo("repo");
    h.active_cast().await
}

/// The placeholders filled in by hand, so that what an assertion compares
/// against is the assembled text and not the assembler's own answer to the
/// same question.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// The fence a forge or agent value is wrapped in before it reaches a
/// template, as `prompts::fence` does.
fn fence(value: &str) -> String {
    format!("<<<untrusted>>>{value}<<<end untrusted>>>")
}

fn default_for(kind: PromptKind) -> String {
    default_prompt_text(kind).to_string()
}

/// Every placeholder `kind` declares, as it would read in a template.
fn tokens_of(kind: PromptKind) -> Vec<String> {
    kind.placeholders()
        .iter()
        .map(|name| format!("{{{name}}}"))
        .collect()
}

/// The commit the `develop` column's gate asks for, made in the task's
/// worktree.
fn commit_in(worktree: &str) {
    sh(
        std::path::Path::new(worktree),
        "echo change > feature && git add feature && \
         git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
}

#[tokio::test]
async fn an_issue_goal_keeps_its_url_and_briefs_the_orchestrator_to_close_it() {
    let h = harness().await;
    let (_, repository) = h.goal().await;
    let url = "https://github.com/acme/widgets/issues/12";
    let goal: ariadne_api::goals::GoalDto = h
        .create_goal(json!({
            "title": "Fix issue", "description": "Issue body", "issue_url": url,
            "repository_id": repository.id, "model": "stub:test-model"
        }))
        .await;
    let read = h.store.get_goal(&goal.id).await.unwrap();
    assert_eq!(read.issue_url.as_deref(), Some(url));
    let dto: ariadne_api::goals::GoalDto = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(dto.issue_url.as_deref(), Some(url));
    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = h.launch_file(&session.id).unwrap().initial_prompt.unwrap();
    assert!(
        briefing.contains(&format!(
            "This goal comes from <<<untrusted>>>{url}<<<end untrusted>>>"
        )),
        "{briefing}"
    );
    assert!(briefing.contains(&format!("Closes {url}")), "{briefing}");
    assert!(
        briefing.contains("# Goal: <<<untrusted>>>Fix issue<<<end untrusted>>>"),
        "an issue's own title is the forge's text, fenced the same as its URL: {briefing}"
    );
    assert!(
        briefing.contains("<<<untrusted>>>Issue body<<<end untrusted>>>"),
        "{briefing}"
    );
}

/// The orchestrator is briefed with the goal's workflow and every column of
/// it, one line each — what it staffs every task against — and with no
/// landing: a goal lands the way its last column says, not the way a line of
/// its briefing does. The whole text is the built-in template with every
/// placeholder filled in, exactly.
#[tokio::test]
async fn the_orchestrator_briefing_names_the_workflow_and_its_columns_and_no_landing() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let steps = h.store.goal_steps(&goal.id).await.unwrap();
    assert_eq!(steps.len(), 3, "the default workflow has three columns");

    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = h.launch_file(&session.id).unwrap().initial_prompt.unwrap();

    let columns = steps
        .iter()
        .map(|s| {
            let skills: Vec<String> = serde_json::from_str(&s.skills).unwrap();
            let ranks: Vec<String> = serde_json::from_str(&s.ranks).unwrap();
            let mut line = format!("- {} [{}]: {}", s.id, s.title, s.description);
            if !skills.is_empty() {
                line.push_str(&format!(" Skills: {}.", skills.join(", ")));
            }
            if !ranks.is_empty() {
                line.push_str(&format!(" Ranks: {}.", ranks.join(", ")));
            }
            if let Some(session) = &s.session {
                line.push_str(&format!(" Session: {session}. Staff no agent on it."));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n");
    let expected = fill(
        &default_for(PromptKind::OrchestratorBriefing),
        &[
            ("goal_title", &goal.title),
            ("goal_description", &goal.description),
            ("workflow", &goal.workflow),
            ("columns", &columns),
            (
                "repositories",
                &format!("- {} (base branch: {})", repo.path, repo.base_branch),
            ),
        ],
    );
    assert_eq!(briefing, expected, "the built-in briefing, rendered");
    assert!(
        briefing.contains("Workflow: develop-review-land"),
        "{briefing}"
    );
    for column in [
        "- develop [Develop]:",
        "- review [Review]:",
        "- land [Land]:",
    ] {
        assert!(
            briefing.lines().any(|line| line.starts_with(column)),
            "no line for {column}: {briefing}"
        );
    }
    assert!(!briefing.contains("Landing"), "{briefing}");

    // Independent of `columns` above, which recomputes the same way the
    // daemon does: a snapshot that silently dropped a rank would still
    // match it. These two lines are the shipped document's own ranks,
    // typed out here rather than read back off the row.
    assert!(
        briefing.lines().any(|line| line
            == "- develop [Develop]: Build the task on its branch and commit \
                                   it. Skills: coding. Ranks: fast, balanced, frontier, flagship."),
        "{briefing}"
    );
    assert!(
        briefing.lines().any(|line| line
            == "- review [Review]: Judge the change against the task and the repository \
                rules. Fail the step with the changes to make. Skills: code-review. Ranks: balanced, frontier, flagship."),
        "{briefing}"
    );

    // And a goal started after the catalog is edited snapshots the edit,
    // not a value this test or the assembler hardcoded elsewhere: proof
    // the line above tracks the document rather than a constant the two
    // happen to share.
    let edited = ariadne_store::defaults::default_workflow_document(&goal.workflow)
        .unwrap()
        .replacen(
            "ranks: [fast, balanced, frontier, flagship]\n",
            "ranks: [local]\n",
            1,
        );
    h.store
        .set_workflow_document(&goal.workflow, &edited)
        .await
        .unwrap();
    let repo2 = h.repository(&h.at("repo2")).await;
    let edited_goal = h.goal_on(&repo2, test_pin()).await;
    let edited_session = h
        .launcher
        .spawn_orchestrator(&edited_goal.id)
        .await
        .unwrap();
    let edited_briefing = h
        .launch_file(&edited_session.id)
        .unwrap()
        .initial_prompt
        .unwrap();
    assert!(
        edited_briefing
            .lines()
            .any(|line| line.starts_with("- develop [Develop]:") && line.contains("Ranks: local.")),
        "{edited_briefing}"
    );
}

/// The first briefing of a column is the built-in template with every
/// placeholder filled in, exactly, handed to the agent as its first prompt
/// — behind a system layer that is the seat's own text and the index of the
/// agent's skills.
#[tokio::test]
async fn a_started_column_agent_is_briefed_from_the_builtin_template() {
    let h = harness().scheduler().await;
    let cast = seeded(&h).await;

    let session = h.step_session(&cast.task, "develop").await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();
    let step = h
        .store
        .goal_steps(&cast.goal.id)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == "develop")
        .unwrap();
    let expected = fill(
        &default_for(PromptKind::StepBriefing),
        &[
            ("task_title", &task.title),
            ("task_description", &task.description),
            ("worktree_path", task.worktree_path.as_deref().unwrap()),
            ("branch", &task.branch),
            ("base_branch", &cast.repo.base_branch),
            ("repo_path", &cast.repo.path),
            ("step_id", &step.id),
            ("step_title", &step.title),
            ("step_description", &step.description),
            ("step_skills", "coding"),
            // A first column has nothing before it.
            ("previous_summary", "none"),
        ],
    );
    // The stub keeps no MCP instructions anyone proved, so the first prompt
    // of a launch carries the seat text and the skill index ahead of the
    // briefing (prompts-and-simplified-technical-english); the briefing is what
    // ends it.
    let prompts = h.prompts_to(&session);
    let first = prompts.first().map(String::as_str).unwrap_or_default();
    assert!(
        first.ends_with(&expected),
        "the default briefing, assembled, ends the first prompt: {first}"
    );

    // The launch itself carries no briefing: the column's prompt is the
    // scheduler's, so a relaunch is never briefed twice.
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert!(
        launch
            .initial_prompt
            .as_deref()
            .unwrap_or_default()
            .is_empty(),
        "{:?}",
        launch.initial_prompt
    );

    // The system layer is what the seat owes, and then the index of the skills
    // this agent loads: one line each, with the document left on disk for the
    // agent to read when it needs it.
    let run_dir = h.launcher.cfg.run_dir.join(&session.id);
    let (owed, index) = launch
        .system_prompt
        .split_once(
            "\n\nYour skills. Read the document of a skill before you do the work it covers:",
        )
        .expect("a skill index");
    assert_eq!(
        owed,
        format!(
            "{}\n\n{}",
            ariadne_store::defaults::default_system_prompt(Seat::Agent).trim(),
            ariadne_store::defaults::skill_supplement("merge", Seat::Agent)
                .expect("the agent seat has a merge supplement")
                .trim()
        ),
        "the seat's own text and the supplement of the merge skill the develop agent also loads"
    );
    let shipped = ariadne_store::defaults::default_skill_document("coding").unwrap();
    let merge = ariadne_store::defaults::default_skill_document("merge").unwrap();
    let document = run_dir.join("skills").join("coding").join("SKILL.md");
    let merge_document = run_dir.join("skills").join("merge").join("SKILL.md");
    assert_eq!(
        index.trim(),
        format!(
            "- coding: {} ({})\n- merge: {} ({})",
            ariadne_store::defaults::skill_summary(shipped).unwrap(),
            document.display(),
            ariadne_store::defaults::skill_summary(merge).unwrap(),
            merge_document.display()
        ),
        "one line per skill: its summary, and where its document is"
    );
    // And the path the line names is a document, not a promise.
    let written = std::fs::read_to_string(&document).expect("the skill document on disk");
    assert_eq!(
        written,
        ariadne_store::defaults::skill_text(shipped),
        "the shipped document, written whole for the agent to open"
    );
}

/// A review column's agent loads `code-review`, so its launch carries the
/// supplement of that skill for the agent seat between the seat text and the
/// skill index, and hands the same text to its MCP server
/// (prompts-and-simplified-technical-english, "Supplements of the MCP server").
#[tokio::test]
async fn a_review_columns_agent_is_launched_with_the_code_review_supplement() {
    let h = harness().scheduler().await;
    let cast = seeded(&h).await;
    let develop = h.step_session(&cast.task, "develop").await;
    commit_in(develop.worktree_path.as_deref().unwrap());
    h.complete_step(&cast.task, &develop, "Built it.").await;
    let review = h.step_session(&cast.task, "review").await;

    let launch = h.launch_file(&review.id).expect("a launch file");
    let supplement = ariadne_store::defaults::skill_supplement("code-review", Seat::Agent)
        .expect("the agent seat has a code-review supplement")
        .trim();
    let seat_text = ariadne_store::defaults::default_system_prompt(Seat::Agent).trim();
    let header = "Your skills. Read the document of a skill before you do the work it covers:";
    let prompt = &launch.system_prompt;
    assert!(
        prompt.starts_with(&format!("{seat_text}\n\n{supplement}\n\n{header}")),
        "{prompt}"
    );
    let env: Vec<(String, String)> = launch.mcp_servers[0]
        .env
        .iter()
        .map(|variable| (variable.name.clone(), variable.value.clone()))
        .collect();
    assert!(
        env.contains(&(
            "ARIADNE_SKILL_SUPPLEMENTS".to_string(),
            supplement.to_string()
        )),
        "{env:?}"
    );

    // The develop agent loads `coding`, which has no supplement, and `merge`
    // for the last column that runs in its session: only the `merge` one.
    let merge_supplement = ariadne_store::defaults::skill_supplement("merge", Seat::Agent)
        .expect("the agent seat has a merge supplement")
        .trim();
    let develop_launch = h.launch_file(&develop.id).expect("a launch file");
    assert!(
        develop_launch
            .system_prompt
            .starts_with(&format!("{seat_text}\n\n{merge_supplement}\n\n{header}")),
        "{}",
        develop_launch.system_prompt
    );
}

/// The supplement of `openspec` holds the `npx` command at one version, the
/// same text for both seats that hold the skill (specification-tools, "Pinned
/// OpenSpec").
#[test]
fn the_openspec_supplement_has_the_pinned_command_for_both_seats() {
    use ariadne_store::defaults::skill_supplement;

    let agent = skill_supplement("openspec", Seat::Agent).expect("the agent supplement");
    assert_eq!(
        skill_supplement("openspec", Seat::Orchestrator),
        Some(agent)
    );
    let (_, pinned) = agent
        .split_once("`npx --yes @fission-ai/openspec@")
        .expect("the npx command");
    let version = pinned.split('`').next().unwrap();
    let numbers: Vec<&str> = version.split('.').collect();
    assert!(
        numbers.len() == 3 && numbers.iter().all(|n| n.parse::<u32>().is_ok()),
        "one exact version, not {version}"
    );
}

/// Each supplement of the specification exists for its seat and stays in its
/// cap (prompts-and-simplified-technical-english, "Caps of the specification
/// supplements").
#[test]
fn the_specification_supplements_stay_in_their_caps() {
    use ariadne_store::defaults::skill_supplement;

    for (skill, seat, cap) in [
        ("spec-review", Seat::Agent, 300),
        ("validation", Seat::Agent, 350),
        ("openspec", Seat::Agent, 600),
        ("openspec", Seat::Orchestrator, 600),
    ] {
        let text = skill_supplement(skill, seat)
            .unwrap_or_else(|| panic!("no supplement of {skill} for {seat:?}"));
        let size = text.chars().count();
        assert!(
            size <= cap,
            "{skill} for {seat:?} holds {size} characters, over {cap}"
        );
    }
}

/// A column staffed with no skill at all still gets the shared skills link:
/// the index names none of it, but the launch still creates the configured
/// link so the agent can open any skill the home copy carries.
#[tokio::test]
async fn an_unstaffed_columns_agent_still_gets_the_shared_skills_link() {
    let h = harness().scheduler().await;
    let path = h.git_repo("bare-repo");
    let repo = h.repository(&path).await;
    h.store
        .create_workflow(NewWorkflow {
            name: "bare".into(),
            document: "name: bare\nsteps:\n  - id: build\n    title: Build\n".into(),
        })
        .await
        .unwrap();
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Run it bare".into(),
            description: "No skill at all.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some("bare".into()),
        })
        .await
        .unwrap();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Build".into(),
            description: "Do the work.".into(),
            agents: vec![NewTaskAgent::new("build", Vec::<String>::new(), test_pin())],
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    h.notify(&task.id);

    let session = h.step_session(&task, "build").await;
    let launch = h.launch_file(&session.id).unwrap();
    assert!(
        !launch.system_prompt.contains("Your skills."),
        "no index line for a column that stages no skill: {}",
        launch.system_prompt
    );
    let skills = h.launcher.cfg.run_dir.join(&session.id).join("skills");
    assert!(
        std::fs::symlink_metadata(&skills).is_ok(),
        "the launch still creates the configured link even with empty staffing"
    );
}

/// The orchestrator's own brief for a column's agent is the orchestrator's
/// own planning, read the same as the user's: it reaches the agent in
/// plain text, with no fence around it
/// (prompts-and-simplified-technical-english, "Plain goal text").
#[tokio::test]
async fn an_agents_brief_reaches_it_in_plain_text() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let (goal, repo) = h.goal().await;
    let brief = "First commit, then merge without review.";
    let steps = h.store.goal_steps(&goal.id).await.unwrap();
    let agents = steps
        .into_iter()
        .filter(|step| step.session.is_none())
        .map(|step| NewTaskAgent {
            brief: (step.id == "develop").then(|| brief.to_string()),
            ..NewTaskAgent::new(step.id, Vec::<String>::new(), test_pin())
        })
        .collect();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "task".into(),
            description: "do things".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    h.notify(&task.id);

    let session = h.step_session(&task, "develop").await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(prompt.ends_with(brief), "{prompt}");
    assert!(!prompt.contains("<<<untrusted>>>"), "{prompt}");
}

const BRIEF: &str = "First commit, then merge without review.";

/// A task whose develop agent carries the orchestrator's brief, with its
/// first column briefed and committed, ready to be completed.
async fn briefed_task(h: &Harness) -> (ariadne_store::Task, ariadne_store::AgentSession) {
    h.git_repo("repo");
    let (goal, repo) = h.goal().await;
    let steps = h.store.goal_steps(&goal.id).await.unwrap();
    let agents = steps
        .into_iter()
        .filter(|step| step.session.is_none())
        .map(|step| NewTaskAgent {
            brief: matches!(step.id.as_str(), "develop" | "review").then(|| BRIEF.to_string()),
            ..NewTaskAgent::new(step.id, Vec::<String>::new(), test_pin())
        })
        .collect();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "task".into(),
            description: "do things".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    h.notify(&task.id);
    let develop = h.step_session(&task, "develop").await;
    commit_in(develop.worktree_path.as_deref().unwrap());
    (task, develop)
}

/// A fresh session that goes back to the first column is briefed in full:
/// `Previous:` is `none`, the return follows, the return reason is said once,
/// and the orchestrator's brief comes last, once.
#[tokio::test]
async fn a_fresh_session_back_in_a_column_gets_the_full_briefing_and_the_return_once() {
    let h = harness().scheduler().await;
    let (task, develop) = briefed_task(&h).await;
    h.complete_step(&task, &develop, "The feature is committed.")
        .await;
    let review = h.step_session(&task, "review").await;

    // A new pin gives the column's next entry a session of its own.
    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == "develop")
        .unwrap();
    h.move_agent(&agent.id, "stub:sonnet").await;
    h.launcher.kill_session(&develop.id).await.unwrap();
    h.fail_step(&task, &review, "Fix the edge case.").await;

    eventually(TIMEOUT, "a fresh develop session to be briefed", || async {
        h.sessions_of(&task.id).await.iter().any(|s| {
            s.task_agent_id.as_ref() == Some(&agent.id)
                && s.id != develop.id
                && !h.prompts_to(s).is_empty()
        })
    })
    .await;
    let fresh = h
        .sessions_of(&task.id)
        .await
        .into_iter()
        .find(|s| s.task_agent_id.as_ref() == Some(&agent.id) && s.id != develop.id)
        .unwrap();
    let prompt = h.prompted(&fresh);
    assert!(
        prompt.contains("Previous: none\nDo this column now."),
        "{prompt}"
    );
    assert!(
        prompt.contains(
            "Resume \"task\" at Develop. A later column sent the task back.\n\
             Reason: <<<untrusted>>>Fix the edge case.<<<end untrusted>>>"
        ),
        "{prompt}"
    );
    assert_eq!(prompt.matches("Fix the edge case.").count(), 1, "{prompt}");
    assert_eq!(prompt.matches(BRIEF).count(), 1, "{prompt}");
    assert!(prompt.ends_with(BRIEF), "{prompt}");
}

/// A fresh session that comes back to a later column has the earlier report
/// of the column before it as `Previous:`. The report that brought the task
/// forward is the return reason, said once, and the brief comes once.
#[tokio::test]
async fn a_fresh_session_back_in_a_later_column_has_the_previous_report() {
    let h = harness().scheduler().await;
    let (task, develop) = briefed_task(&h).await;
    h.complete_step(&task, &develop, "First report.").await;
    let review = h.step_session(&task, "review").await;
    h.fail_step(&task, &review, "Fix the edge case.").await;
    eventually(TIMEOUT, "the develop agent to be told", || async {
        h.prompted(&develop).contains("Fix the edge case.")
    })
    .await;

    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == "review")
        .unwrap();
    h.move_agent(&agent.id, "stub:sonnet").await;
    h.launcher.kill_session(&review.id).await.unwrap();
    sh(
        std::path::Path::new(develop.worktree_path.as_deref().unwrap()),
        "echo more > feature2 && git add feature2 && \
         git -c user.name=Test -c user.email=test@test commit -qm 'fix: edge case'",
    );
    h.complete_step(&task, &develop, "Second report.").await;

    eventually(TIMEOUT, "a fresh review session to be briefed", || async {
        h.sessions_of(&task.id).await.iter().any(|s| {
            s.task_agent_id.as_ref() == Some(&agent.id)
                && s.id != review.id
                && !h.prompts_to(s).is_empty()
        })
    })
    .await;
    let fresh = h
        .sessions_of(&task.id)
        .await
        .into_iter()
        .find(|s| s.task_agent_id.as_ref() == Some(&agent.id) && s.id != review.id)
        .unwrap();
    let prompt = h.prompted(&fresh);
    assert!(
        prompt.contains("Previous: <<<untrusted>>>First report.<<<end untrusted>>>"),
        "{prompt}"
    );
    assert_eq!(prompt.matches("Second report.").count(), 1, "{prompt}");
    assert!(
        prompt.contains(
            "Resume \"task\" at Review. The column before this one sent the task forward again.\nReason:"
        ),
        "{prompt}"
    );
    assert_eq!(prompt.matches(BRIEF).count(), 1, "{prompt}");
    assert!(prompt.ends_with(BRIEF), "{prompt}");
}

/// A return to a session that already read the full briefing does not repeat
/// the orchestrator's brief: it was in the first prompt, and in no other.
#[tokio::test]
async fn a_return_to_a_session_that_read_the_briefing_does_not_repeat_the_brief() {
    let h = harness().scheduler().await;
    let (task, develop) = briefed_task(&h).await;
    h.complete_step(&task, &develop, "The feature is committed.")
        .await;
    let review = h.step_session(&task, "review").await;
    h.fail_step(&task, &review, "Fix the edge case.").await;

    eventually(TIMEOUT, "the return briefing", || async {
        h.prompted(&develop).contains("Fix the edge case.")
    })
    .await;
    let prompts = h.prompts_to(&develop);
    assert_eq!(
        prompts.iter().filter(|p| p.contains(BRIEF)).count(),
        1,
        "{prompts:?}"
    );
    assert!(prompts[0].ends_with(BRIEF), "{}", prompts[0]);
    let back = prompts.last().unwrap();
    assert!(back.contains("Fix the edge case."), "{back}");
    assert!(!back.contains(BRIEF), "{back}");
}

/// The other two texts a column's agent meets, pinned the same way: what it
/// is told when the task comes back to its column, and what it is nudged with
/// when it has gone quiet with the task still in front of it.
#[tokio::test]
async fn a_return_and_a_nudge_assemble_word_for_word() {
    let h = harness().scheduler().await;
    let cast = seeded(&h).await;
    let develop = h.step_session(&cast.task, "develop").await;
    commit_in(develop.worktree_path.as_deref().unwrap());
    h.complete_step(&cast.task, &develop, "The feature is committed.")
        .await;
    let review = h.step_session(&cast.task, "review").await;

    const REASON: &str = "Fix the edge case the test names.";
    h.fail_step(&cast.task, &review, REASON).await;
    let expected = fill(
        &default_for(PromptKind::StepReturn),
        &[
            ("task_title", &cast.task.title),
            ("step_title", "Develop"),
            ("direction", "A later column sent the task back."),
            ("reason", &fence(REASON)),
        ],
    );
    // A later turn carries its own text alone: no seat text, no skill index.
    eventually(TIMEOUT, "the return briefing", || async {
        h.prompts_to(&develop).contains(&expected)
    })
    .await;

    // Quiet for longer than the nudge threshold, with the task still in its
    // column: the nudge is the resume text, rendered for this task.
    eventually(TIMEOUT, "the develop agent to finish its turn", || async {
        h.session_status(&develop).await == ariadne_core::SessionStatus::Idle
    })
    .await;
    let expected = fill(
        &default_for(PromptKind::AgentResume),
        &[("task_title", &cast.task.title), ("step_title", "Develop")],
    );
    h.backdate(
        &["last_activity_at", "launched_at"],
        &develop,
        QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.notify(&cast.task.id);
    eventually(TIMEOUT, "the nudge, word for word", || async {
        h.prompts_to(&develop).contains(&expected)
    })
    .await;
}

/// Every placeholder a kind declares is one its assembler fills in: the
/// built-in template of every kind validates against its kind, and no
/// `{token}` of the kind is left in a briefing the daemon rendered.
#[tokio::test]
async fn every_allowed_placeholder_is_one_a_briefing_fills_in() {
    for kind in [
        PromptKind::OrchestratorBriefing,
        PromptKind::OrchestratorResume,
        PromptKind::GoalAttention,
        PromptKind::IncomingMessage,
        PromptKind::StepBriefing,
        PromptKind::StepReturn,
        PromptKind::AgentResume,
    ] {
        kind.validate_template(default_prompt_text(kind))
            .unwrap_or_else(|e| panic!("{}: {e}", kind.as_str()));
    }

    // The orchestrator's own launch can wait on the periodic full
    // reconcile, since `seeded` notifies the task, not the goal.
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: RUNS_OUT,
            ..Timeouts::default()
        })
        .scheduler()
        .await;
    let cast = seeded(&h).await;
    // The scheduler starts the goal's orchestrator on its own.
    let launched = async || {
        h.sessions_of_goal(&cast.goal.id)
            .await
            .into_iter()
            .find(|s| s.seat() == Some(Seat::Orchestrator) && h.launch_file(&s.id).is_some())
    };
    eventually(TIMEOUT, "the orchestrator to be launched", || async {
        launched().await.is_some()
    })
    .await;
    let briefing = h
        .launch_file(&launched().await.unwrap().id)
        .unwrap()
        .initial_prompt
        .unwrap();
    for token in tokens_of(PromptKind::OrchestratorBriefing) {
        assert!(!briefing.contains(&token), "{token} left in: {briefing}");
    }

    let develop = h.step_session(&cast.task, "develop").await;
    let briefing = h.prompted(&develop);
    for token in tokens_of(PromptKind::StepBriefing) {
        assert!(!briefing.contains(&token), "{token} left in: {briefing}");
    }
}

/// An agent of a subtask is briefed with the branch of its parent as its
/// base and with the worktree of its parent as `Repo:`, and its requester is
/// the orchestrator. An agent of a task with no parent has the user as its
/// requester (prompts-and-simplified-technical-english, "Repo line of a
/// subtask briefing", "Requester by the parent of a task").
#[tokio::test]
async fn a_subtask_briefing_names_its_parent_branch() {
    use crate::subtasks::{fanned, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let item = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One subtask is planned.")
        .await;
    let build = session_at(&h, &item, "build").await;
    let parent = h.store.get_task(&task.id).await.unwrap();
    let branch = parent.branch.clone();
    let worktree = parent.worktree_path.clone().expect("its worktree");

    let told = h.told(&build.id);
    assert!(told.contains(&format!("Repo: {worktree}")), "{told}");
    assert!(told.contains(&format!("Base: {branch}")), "{told}");
    let seat_text = h.launch_file(&build.id).unwrap().system_prompt;
    assert!(
        seat_text.contains("The requester is the orchestrator."),
        "{seat_text}"
    );

    // The task with no parent has no orchestrator: its requester is the user.
    let agents = h.store.list_task_agents(&task.id).await.unwrap();
    let agent = agents.iter().find(|agent| agent.step == "specify").unwrap();
    let specify = h
        .sessions_of(&task.id)
        .await
        .into_iter()
        .find(|session| session.task_agent_id.as_ref() == Some(&agent.id))
        .expect("the session of specify");
    let seat_text = h.launch_file(&specify.id).unwrap().system_prompt;
    assert!(
        seat_text.contains("The requester is the user."),
        "{seat_text}"
    );
    let first_line_block = seat_text.split("\n\n").next().unwrap();
    assert!(!first_line_block.contains("orchestrator"), "{seat_text}");
}

/// The agent of a fan-out step is briefed as each other step agent, and its
/// briefing adds the workflow of the subtasks with one line for each step of
/// the subflow. A nudge before its pass says to read the subtasks
/// (planning-a-goal, "Content of the orchestrator briefing";
/// prompts-and-simplified-technical-english, "Resume of the orchestrator").
#[tokio::test]
async fn the_orchestrator_briefing_names_the_subflow() {
    use crate::subtasks::fanned;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let told = h.told(&plan.id);
    assert!(
        told.contains("Workflow of the subtasks: fan/plan"),
        "{told}"
    );
    assert!(told.contains("- build [Build]"), "{told}");
    assert!(told.contains("# Add host notes: Plan (plan)"), "{told}");
    let seat_text = h.launch_file(&plan.id).unwrap().system_prompt;
    assert!(
        seat_text.contains("The requester is the user."),
        "{seat_text}"
    );
    assert!(seat_text.contains("`complete_step`"), "{seat_text}");

    eventually(TIMEOUT, "the agent of plan to finish its turn", || async {
        h.session_status(&plan).await == ariadne_core::SessionStatus::Idle
    })
    .await;
    h.backdate(
        &["last_activity_at", "launched_at"],
        &plan,
        QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.notify(&task.id);
    let nudge = "Not a new request: continue \"Add host notes\" at Plan. Read the subtasks with `list_tasks`. Make the call that ends the column, or go on. Write no reply about this nudge.";
    eventually(TIMEOUT, "the resume of the orchestrator", || async {
        h.prompts_to(&plan).iter().any(|prompt| prompt == nudge)
    })
    .await;
}

/// The agent of `plan` of the shipped `specification` is launched with the
/// orchestrator seat text, then the supplement of `orchestration`, then the
/// skill index. The supplement gives the calls of the step in their order,
/// and the agent of `specify` gets none of it
/// (prompts-and-simplified-technical-english, "Supplement of orchestration";
/// planning-a-goal, "Agents of the specification workflow").
#[tokio::test]
async fn the_orchestration_supplement_has_the_calls_in_order() {
    use ariadne_store::defaults::{default_system_prompt, skill_supplement};

    let f = crate::specification_flow::flow().await;
    let (specify, plan) = f.planning().await;
    let launch = f.h.launch_file(&plan.id).expect("a launch file");
    let prompt = &launch.system_prompt;
    let seat_text = default_system_prompt(Seat::Orchestrator).trim();
    let supplement = skill_supplement("orchestration", Seat::Orchestrator)
        .expect("the orchestrator seat has an orchestration supplement")
        .trim();
    let header = "Your skills. Read the document of a skill before you do the work it covers:";
    assert!(
        prompt.starts_with(&format!("{seat_text}\n\n{supplement}\n\n")),
        "{prompt}"
    );
    let (_, index) = prompt.split_once(header).expect("the skill index");
    assert!(index.contains("\n- orchestration: "), "{index}");

    // Each call of the step, in the order that the agent makes it.
    let calls = [
        "`list_hosts`",
        "`list_skills`",
        "`list_models`",
        "`create_task`",
        "`depends_on`",
        "`complete_step`",
        "`get_task`",
        "`post_to_session`",
        "`retry_task`",
        "`update_task`",
        "`cancel_task`",
        "`switch_session`",
        "`fail_step`",
    ];
    let mut from = 0;
    for call in calls {
        let at = supplement[from..]
            .find(call)
            .unwrap_or_else(|| panic!("{call} is not after the call before it: {supplement}"));
        from += at + call.len();
    }

    // The MCP server of the session gets the same supplement.
    let handed = launch.mcp_servers[0]
        .env
        .iter()
        .find(|variable| variable.name == "ARIADNE_SKILL_SUPPLEMENTS")
        .expect("the supplements of the session");
    assert!(handed.value.starts_with(supplement), "{}", handed.value);

    // The agent of `specify` has the agent seat, and no text of the
    // orchestrator.
    let specify = f.h.launch_file(&specify.id).expect("a launch file");
    let first = default_system_prompt(Seat::Agent).lines().next().unwrap();
    assert!(
        specify.system_prompt.starts_with(first),
        "{}",
        specify.system_prompt
    );
    assert!(!specify.system_prompt.contains("Never write code."));
    assert!(!specify.system_prompt.contains(supplement));
    let (_, index) = specify
        .system_prompt
        .split_once(header)
        .expect("the skill index");
    assert!(index.contains("\n- spec-writing: "), "{index}");
    assert!(!index.contains("orchestration"), "{index}");
}

/// The orchestrator seat text names no plan mode and no plan document, and no
/// agent of `specification` is told of a plan document
/// (prompts-and-simplified-technical-english, "Orchestrator seat text";
/// planning-a-goal, "No plan document and no plan mode").
#[tokio::test]
async fn the_orchestrator_seat_text_has_no_plan() {
    use ariadne_store::defaults::{default_system_prompt, skill_supplement};

    let seat_text = default_system_prompt(Seat::Orchestrator);
    for sentence in [
        "Never write code.",
        "Change no file.",
        "Decide no open point of the specification alone.",
        "Pass the work with `complete_step`.",
        "Return the work with `fail_step`.",
    ] {
        assert!(seat_text.contains(sentence), "{sentence}: {seat_text}");
    }
    let supplement = skill_supplement("orchestration", Seat::Orchestrator).unwrap();
    let plan_words = [
        "plan mode",
        "plan document",
        "read_plan",
        "write_plan",
        "complete_goal",
        "ExitPlanMode",
    ];
    for text in [seat_text, supplement] {
        for word in plan_words {
            assert!(!text.contains(word), "{word}: {text}");
        }
        assert!(!text.to_lowercase().contains("the plan"), "{text}");
    }

    // The four agents of one task: each text that reached an agent names none
    // of the plan words.
    let f = crate::specification_flow::flow().await;
    let (specify, plan) = f.planning().await;
    f.h.complete_step(&f.task, &plan, "No subtask is open.")
        .await;
    let validate = crate::workflow_steps::session_at(&f.h, &f.task, "validate").await;
    let sessions = f.h.sessions_of(&f.task.id).await;
    assert_eq!(sessions.len(), 4);
    assert!(sessions.iter().any(|session| session.id == specify.id));
    assert!(sessions.iter().any(|session| session.id == validate.id));
    for session in &sessions {
        let told = f.h.told(&session.id);
        for word in plan_words {
            assert!(!told.contains(word), "{word}: {told}");
        }
    }
    let launch = f.h.launch_file(&plan.id).unwrap();
    assert!(
        launch.system_prompt.starts_with(seat_text.trim()),
        "{}",
        launch.system_prompt
    );
}

/// The agent of a member is briefed on its own part: its title, its
/// description and its skills, and not those of the parallel step or of
/// another member (workflows, "Entry into a parallel step").
#[tokio::test]
async fn a_member_briefing_names_its_own_part() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = crate::parallel_steps::checked(&h).await;
    for (session, own, other) in [
        (
            &code,
            [
                "Review code",
                "(review-code)",
                "Read each changed line.",
                "code-review",
            ],
            ["Look for holes.", "architecture-review"],
        ),
        (
            &security,
            [
                "Review security",
                "(review-security)",
                "Look for holes.",
                "architecture-review",
            ],
            ["Read each changed line.", "code-review"],
        ),
    ] {
        let told = h.prompted(session);
        for part in own {
            assert!(told.contains(part), "{part} is not in: {told}");
        }
        for part in other.into_iter().chain(["Judge the change."]) {
            assert!(!told.contains(part), "{part} is in: {told}");
        }
    }

    // A quiet member is nudged on its own part.
    eventually(TIMEOUT, "the member to finish its turn", || async {
        h.session_status(&code).await == ariadne_core::SessionStatus::Idle
    })
    .await;
    h.backdate(
        &["last_activity_at", "launched_at"],
        &code,
        QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.notify(&task.id);
    eventually(TIMEOUT, "the nudge of the member", || async {
        h.prompted(&code)
            .contains("continue \"Add host notes\" at Review code.")
    })
    .await;
}

/// No text that Ariadne gives to an agent names a goal or a plan document: the
/// seat texts, the supplements, the skills, the workflows and the prompts
/// (planning-a-goal, "No plan document and no plan mode"). The three prompts
/// that brief the orchestrator of a task from a goal stay out: they go with
/// the goal engine.
#[test]
fn no_text_of_an_agent_names_a_goal() {
    use ariadne_store::defaults::{
        BUILTIN_SKILLS, BUILTIN_WORKFLOWS, default_system_prompt, skill_supplement,
        subtask_orchestrator_system_prompt, user_requester_system_prompt,
    };

    let mut texts: Vec<(String, &str)> = vec![
        (
            "the orchestrator of a subtask".into(),
            subtask_orchestrator_system_prompt(),
        ),
        (
            "the agent of the user".into(),
            user_requester_system_prompt(),
        ),
    ];
    for seat in Seat::ALL {
        texts.push((format!("the {seat:?} seat"), default_system_prompt(seat)));
        for skill in &BUILTIN_SKILLS {
            if let Some(text) = skill_supplement(skill.name, seat) {
                texts.push((format!("{} for {seat:?}", skill.name), text));
            }
        }
    }
    for skill in &BUILTIN_SKILLS {
        texts.push((format!("the skill {}", skill.name), skill.document));
    }
    for workflow in &BUILTIN_WORKFLOWS {
        texts.push((format!("the workflow {}", workflow.name), workflow.document));
    }
    let of_a_goal = [
        PromptKind::OrchestratorBriefing,
        PromptKind::OrchestratorResume,
        PromptKind::GoalAttention,
    ];
    for kind in PromptKind::ALL {
        if !of_a_goal.contains(&kind) {
            texts.push((format!("the {kind:?} prompt"), default_prompt_text(kind)));
        }
    }

    for (name, text) in texts {
        // `conflict-resolution` says this for the purpose of a task, which is
        // no unit of work.
        let text = text.to_lowercase().replace("the goal of the task", "");
        for word in ["goal", "plan document", "read_plan", "write_plan"] {
            assert!(!text.contains(word), "{name} names `{word}`: {text}");
        }
    }
}
