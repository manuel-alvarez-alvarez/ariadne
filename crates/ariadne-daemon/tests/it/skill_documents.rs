//! Integration tests for the documents a skill owns.
//!
//! The contract is that a skill carries one text — the one Ariadne ships until
//! somebody writes over it, resettable to that shipped text by dropping what
//! was written — and that a shipped skill is reset rather than deleted while
//! one of the user's own is deleted rather than reset. What an agent is
//! briefed with around a skill is Ariadne's own, and no route reads or writes
//! it.

use crate::common;

use axum::http::StatusCode;

use ariadne_api::skills::{SkillDto, SkillSeat};
use ariadne_api::tasks::TaskDto;
use ariadne_core::{Actor, GoalStatus, Landing, Seat, TaskStatus};
use ariadne_store::defaults::{
    BUILTIN_SKILLS, ORCHESTRATION_SKILL, PR_BABYSIT_SKILL, default_skill_document,
    default_system_prompt, skill_text,
};
use ariadne_store::{AgentSession, NewSkill, NewTask, NewTaskAgent, Store, Task};

use common::{Harness, delete, get, harness, post, post_json, put_json};

/// A shipped skill runs on the text Ariadne ships and stores none of it; a
/// text written over it is the skill's own until the reset takes it back off.
#[tokio::test]
async fn a_shipped_skill_runs_on_the_document_ariadne_ships() {
    let h = harness().await;
    for name in ["coding", "openspec"] {
        let shipped: SkillDto = h
            .json(get(&format!("/v1/skills/{name}")), StatusCode::OK)
            .await;
        assert_eq!(shipped.document, default_skill_document(name).unwrap());
        assert!(shipped.document_is_default);
        assert!(shipped.builtin);

        let edited: SkillDto = h
        .json(
            put_json(
                &format!("/v1/skills/{name}"),
                serde_json::json!({ "document": format!("---\nname: {name}\ndescription: ours\n---\n") }),
            ),
            StatusCode::OK,
        )
        .await;
        assert_eq!(edited.summary, "ours");
        assert!(!edited.document_is_default);

        let reset: SkillDto = h
            .json(
                post(&format!("/v1/skills/{name}/document/reset")),
                StatusCode::OK,
            )
            .await;
        assert_eq!(reset.document, default_skill_document(name).unwrap());
        assert!(
            reset.document_is_default,
            "the reset dropped the text rather than copying the default in"
        );
    }
}

/// Every skill Ariadne ships is seeded into a fresh database, and every one of
/// them says in one line what it is for: the index an agent reads is that line
/// and nothing else, so a skill without one is a skill nobody can choose.
#[tokio::test]
async fn every_shipped_skill_is_seeded_and_describes_itself() {
    let h = harness().await;
    let skills: Vec<SkillDto> = h.json(get("/v1/skills"), StatusCode::OK).await;

    assert_eq!(skills.len(), BUILTIN_SKILLS.len());
    for shipped in &BUILTIN_SKILLS {
        let found = skills
            .iter()
            .find(|s| s.name == shipped.name)
            .unwrap_or_else(|| panic!("{} was not seeded", shipped.name));
        assert!(found.builtin);
        assert!(
            !found.summary.is_empty(),
            "{} describes itself nowhere",
            found.name
        );
    }
}

/// The API carries the seat a skill serves, so clients can keep the
/// orchestrator's playbook visible without offering it for task staffing.
#[tokio::test]
async fn a_skill_dto_names_the_seat_it_serves() {
    let h = harness().await;

    let orchestration: SkillDto = h
        .json(get("/v1/skills/orchestration"), StatusCode::OK)
        .await;
    let coding: SkillDto = h.json(get("/v1/skills/coding"), StatusCode::OK).await;
    // The Skills screen lists what the catalog route answers.
    let listed: Vec<SkillDto> = h.json(get("/v1/skills"), StatusCode::OK).await;
    let explainer = listed
        .iter()
        .find(|skill| skill.name == "explainer")
        .unwrap();

    assert_eq!(orchestration.seat, SkillSeat::Orchestrator);
    assert_eq!(coding.seat, SkillSeat::Task);
    assert_eq!(explainer.seat, SkillSeat::Explainer);
    assert!(explainer.builtin && explainer.document_is_default);
}

/// A skill of the user's own carries its own text, because nothing Ariadne
/// ships answers to its name — so there is nothing to reset it to, and the
/// refusal says as much rather than emptying it.
#[tokio::test]
async fn a_skill_of_your_own_is_deleted_rather_than_reset() {
    let h = harness().await;

    let mine: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "api-design",
                    "document": "---\nname: api-design\ndescription: mine\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert!(!mine.builtin);
    assert_eq!(mine.summary, "mine");

    let (status, _) = h.send(post("/v1/skills/api-design/document/reset")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = h.send(delete("/v1/skills/api-design")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h.send(get("/v1/skills/api-design")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A skill a nonterminal goal's agent still loads is a 409; the same delete
/// succeeds once that goal ends, since nothing more will ever staff from it.
#[tokio::test]
async fn a_skill_is_freed_for_deletion_once_the_goal_loading_it_ends() {
    let h = harness().await;
    h.store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: mine\n---\n".into(),
        })
        .await
        .unwrap();
    let (goal, repo) = h.goal().await;
    h.store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Shape it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new(
                "develop",
                ["api-design"],
                common::test_pin(),
            )],
            depends_on: vec![],
        })
        .await
        .unwrap();

    let (status, _) = h.send(delete("/v1/skills/api-design")).await;
    assert_eq!(status, StatusCode::CONFLICT);

    h.store
        .end_goal(&goal.id, GoalStatus::Completed)
        .await
        .unwrap();

    let (status, _) = h.send(delete("/v1/skills/api-design")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h.send(get("/v1/skills/api-design")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A name with `/`, `\`, `..`, a space, a leading dot or a leading hyphen is
/// not shaped as a skill name, or does not stay a direct entry under the
/// skills directory once joined onto it: `sync_skills` writes `SKILL.md`
/// under `skills_dir.join(name)`, and accepting one of these would write
/// outside it.
#[tokio::test]
async fn a_skill_name_outside_the_shape_is_refused() {
    let h = harness().await;
    for name in [
        "../escape",
        "a/b",
        "a\\b",
        "api design",
        ".hidden",
        "-leading",
    ] {
        let err = h
            .error(
                post_json(
                    "/v1/skills",
                    serde_json::json!({
                        "name": name,
                        "document": "---\nname: x\ndescription: x\n---\n",
                    }),
                ),
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await;
        assert!(
            err.error.message.contains("skill name"),
            "{name:?}: {}",
            err.error.message
        );
    }
    let escaped = h.launcher.cfg.skills_dir.parent().unwrap().join("escape");
    assert!(
        !escaped.exists(),
        "a name with `..` wrote outside the skills directory"
    );
}

/// The looser rule: ASCII letters in either case, digits, hyphens and
/// underscores, not leading with a hyphen — wider than kebab-case, and
/// still shaped enough to stay one entry under the skills directory.
#[tokio::test]
async fn a_mixed_case_name_with_an_underscore_and_a_digit_is_accepted() {
    let h = harness().await;
    let created: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "My_Skill2",
                    "document": "---\nname: x\ndescription: x\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.name, "My_Skill2");
}

/// A case-insensitive volume — the macOS default, and Windows's own —
/// writes `Demo` and `demo` to one directory: distinct rows by the exact
/// name the database compares would still collide the moment the sync
/// wrote both, one document silently overwriting the other. The second
/// name is refused before either ever reaches the filesystem.
#[tokio::test]
async fn a_name_differing_only_in_case_from_an_existing_skill_is_refused() {
    let h = harness().await;
    let _: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "Demo",
                    "document": "---\nname: x\ndescription: x\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;

    let (status, _) = h
        .send(post_json(
            "/v1/skills",
            serde_json::json!({
                "name": "demo",
                "document": "---\nname: x\ndescription: y\n---\n",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let kept: SkillDto = h.json(get("/v1/skills/Demo"), StatusCode::OK).await;
    assert_eq!(
        kept.summary, "x",
        "the first skill's document was overwritten"
    );
}

/// A name that passes the slug check is still refused the write where a
/// symlink already sits at its directory: `sync_skills` never follows one,
/// to decide a name is stale or to write through it, so nothing lands
/// outside the skills directory and the create still leaves the skill
/// readable at its own, now real, directory.
#[tokio::test]
async fn a_symlinked_skill_directory_is_never_written_through() {
    let h = harness().await;
    let outside = tempfile::tempdir().unwrap();
    let skills_dir = &h.launcher.cfg.skills_dir;
    std::fs::create_dir_all(skills_dir).unwrap();
    let link = skills_dir.join("safe");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();

    let created: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "safe",
                    "document": "---\nname: safe\ndescription: safe\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.name, "safe");

    assert!(
        !outside.path().join("SKILL.md").exists(),
        "wrote through the symlink to outside the skills directory"
    );
    assert!(
        !std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the symlink at the skill's own directory survived the sync"
    );
    assert_eq!(
        std::fs::read_to_string(link.join("SKILL.md")).unwrap(),
        created.document,
        "the skill was not written to its own, now real, directory"
    );
}

/// The same proof one level down: a real directory already at a slug-valid
/// name, but its `SKILL.md` itself is the symlink. Writing the real document
/// never goes through it either.
#[tokio::test]
async fn a_symlinked_skill_md_is_never_written_through() {
    let h = harness().await;
    let outside = tempfile::tempdir().unwrap();
    let decoy = outside.path().join("decoy.md");
    std::fs::write(&decoy, "not a skill").unwrap();
    let skills_dir = &h.launcher.cfg.skills_dir;
    let dir = skills_dir.join("also-safe");
    std::fs::create_dir_all(&dir).unwrap();
    let document_path = dir.join("SKILL.md");
    std::os::unix::fs::symlink(&decoy, &document_path).unwrap();

    let created: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "also-safe",
                    "document": "---\nname: also-safe\ndescription: also safe\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;

    assert_eq!(
        std::fs::read_to_string(&decoy).unwrap(),
        "not a skill",
        "wrote through the symlink to a file outside the skill's own directory"
    );
    assert!(
        !std::fs::symlink_metadata(&document_path)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the symlinked SKILL.md survived the sync"
    );
    assert_eq!(
        std::fs::read_to_string(&document_path).unwrap(),
        created.document,
        "the skill was not written to its own, now real, SKILL.md"
    );
}

/// A configured `skills_dir` that is itself a symlink — a home moved onto
/// another volume, say — is resolved once up front, so every write and
/// every stale-entry read goes through its real target. Opening the
/// symlink path itself with `O_NOFOLLOW`, as a skill's own write does,
/// would refuse it outright and fail the sync for every skill.
#[tokio::test]
async fn a_symlinked_skills_root_still_syncs_through_its_target() {
    let h = harness().await;
    let real_skills_dir = h.launcher.cfg.skills_dir.clone();
    let link = real_skills_dir.parent().unwrap().join("skills-link");
    std::os::unix::fs::symlink(&real_skills_dir, &link).unwrap();

    ariadne_daemon::agents::sync_skills(&h.store, &link, &h.launcher.cfg.native_home)
        .await
        .unwrap();

    assert!(
        std::fs::read_to_string(link.join("coding").join("SKILL.md")).is_ok(),
        "a skills_dir that is itself a symlink must still sync through its target"
    );
}

/// A write that keeps failing is reported by `sync_skills` itself: a
/// skill's own directory refusing new entries fails every attempt at a
/// temporary file, and the function answers `Err` for it rather than
/// logging the failure and still answering `Ok`, which is what a caller —
/// the create route among them — reads as "every skill is now on disk."
#[tokio::test]
async fn sync_skills_reports_a_persistently_failing_write() {
    use std::os::unix::fs::PermissionsExt;

    let h = harness().await;
    let skills_dir = h.launcher.cfg.skills_dir.clone();
    let _: SkillDto = h
        .json(
            post_json(
                "/v1/skills",
                serde_json::json!({
                    "name": "broken",
                    "document": "---\nname: broken\ndescription: broken\n---\n",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;

    let dir = skills_dir.join("broken");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let result =
        ariadne_daemon::agents::sync_skills(&h.store, &skills_dir, &h.launcher.cfg.native_home)
            .await;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert!(
        result.is_err(),
        "a persistently failing write must not be reported as Ok"
    );
}

/// And the other way round: a shipped skill is reset rather than deleted, so
/// the catalog cannot be emptied by mistake.
#[tokio::test]
async fn a_shipped_skill_cannot_be_deleted() {
    let h = harness().await;
    let (status, _) = h.send(delete("/v1/skills/coding")).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// The orchestrator's playbook is the `orchestration` skill, and it reaches
/// an orchestrator session the way a task agent's skills reach it: the system
/// prompt is the seat text, then the skill's orchestrator supplement with the
/// calls of its steps (prompts-and-simplified-technical-english, "Order of the
/// system prompt"), then an index naming the skill, and the path the index
/// names holds the document in the run directory.
#[tokio::test]
async fn an_orchestrator_session_indexes_the_orchestration_skill() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();

    let run_dir = h.launcher.cfg.run_dir.join(&session.id);
    let system = h
        .launch_file(&session.id)
        .expect("a launch file")
        .system_prompt;
    let (owed, index) = system
        .split_once(
            "\n\nYour skills. Read the document of a skill before you do the work it covers:",
        )
        .expect("a skill index");
    let supplement =
        ariadne_store::defaults::skill_supplement(ORCHESTRATION_SKILL, Seat::Orchestrator)
            .expect("the orchestrator seat has an orchestration supplement")
            .trim();
    let tool = ariadne_store::defaults::skill_supplement("openspec", Seat::Orchestrator)
        .expect("the orchestrator seat has an openspec supplement")
        .trim();
    assert_eq!(
        owed,
        format!(
            "{}\n\n{supplement}\n\n{tool}",
            default_system_prompt(Seat::Orchestrator).trim()
        ),
        "the seat's own text, then the supplements, word for word out of the code"
    );
    let document = run_dir
        .join("skills")
        .join(ORCHESTRATION_SKILL)
        .join("SKILL.md");
    assert!(
        index.contains(&format!("- {ORCHESTRATION_SKILL}: "))
            && index.contains(&document.display().to_string()),
        "one line naming the skill and where its document is: {index}"
    );
    // And the path the line names is the document, not a promise.
    assert_eq!(
        std::fs::read_to_string(&document).expect("the document on disk"),
        skill_text(default_skill_document(ORCHESTRATION_SKILL).unwrap()),
        "the shipped playbook, written whole for the agent to open"
    );
}

/// The playbook is editable like any shipped skill. Each session's link
/// reads the home copy live, so an edit reaches an existing session and the
/// next launch.
#[tokio::test]
async fn an_edited_orchestration_skill_reaches_the_next_launch() {
    let h = harness().await;
    let goal = h.planning_goal().await;

    let first = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();

    const EDITED: &str = "---\nname: orchestration\ndescription: our playbook\n---\nAsk twice.\n";
    h.store
        .set_skill_document(ORCHESTRATION_SKILL, EDITED)
        .await
        .unwrap();
    // A direct store edit, unlike the `PUT /v1/skills/:name` route, does not
    // sync the home copy itself; the daemon call it bypasses is what a real
    // edit goes through.
    ariadne_daemon::agents::sync_skills(
        &h.store,
        &h.launcher.cfg.skills_dir,
        &h.launcher.cfg.native_home,
    )
    .await
    .unwrap();

    let first_document = h
        .launcher
        .cfg
        .run_dir
        .join(&first.id)
        .join("skills")
        .join(ORCHESTRATION_SKILL)
        .join("SKILL.md");
    assert_eq!(
        std::fs::read_to_string(&first_document).unwrap(),
        EDITED,
        "the existing session's link reads the edited home document"
    );
    h.launcher.kill_session(&first.id).await.unwrap();

    let second = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let document = h
        .launcher
        .cfg
        .run_dir
        .join(&second.id)
        .join("skills")
        .join(ORCHESTRATION_SKILL)
        .join("SKILL.md");
    assert_eq!(
        std::fs::read_to_string(&document).unwrap(),
        EDITED,
        "the next launch reads the edited document"
    );
}

/// The session of the agent of column `step`, once the scheduler has started
/// it: the goal is active and the task in progress, and the daemon moves it
/// forward to that column.
async fn column_session(h: &Harness, task: &Task, step: &str) -> AgentSession {
    h.advance_to(task, step).await;
    h.notify(&task.id);
    h.step_session(task, step).await
}

/// Where a session's launch wrote the document of `skill`.
fn skill_file(h: &Harness, session: &AgentSession, skill: &str) -> std::path::PathBuf {
    h.launcher
        .cfg
        .run_dir
        .join(&session.id)
        .join("skills")
        .join(skill)
        .join("SKILL.md")
}

/// A column's agent loads the skills it is staffed on, and no other: the
/// `land` column of a task that lands by a request runs in the develop session, so that
/// agent is indexed on `coding` and on `pr-babysit`, over the seat text every
/// column's agent owes.
#[tokio::test]
async fn a_columns_agent_loads_its_staffed_skills_and_a_request_landing_loads_pr_babysit() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let cast = h.active_cast_landing(Landing::Pr).await;
    let pr = column_session(&h, &cast.task, "land").await;

    let launch = h.launch_file(&pr.id).expect("a launch file");
    assert!(
        launch
            .system_prompt
            .starts_with(default_system_prompt(Seat::Agent).trim()),
        "the seat's own text first: {}",
        launch.system_prompt
    );
    assert!(
        launch
            .system_prompt
            .contains(&format!("- {PR_BABYSIT_SKILL}: ")),
        "{}",
        launch.system_prompt
    );
    assert!(
        launch.system_prompt.contains("- coding: "),
        "the request column runs in the develop session, which keeps its own skill: {}",
        launch.system_prompt
    );
    let document = skill_file(&h, &pr, PR_BABYSIT_SKILL);
    assert_eq!(
        std::fs::read_to_string(&document).expect("the document on disk"),
        skill_text(default_skill_document(PR_BABYSIT_SKILL).unwrap())
    );
    assert!(
        skill_file(&h, &pr, "coding").is_file(),
        "the link carries every skill the home copy holds, staffed or not"
    );
}

/// `pull-request` left the catalog: opening a request is the daemon's own
/// tool now, behind `open_pull_request`, so no agent reads a skill for it —
/// not even the agent of a `pr` column.
///
/// An old staffing on it is the kept-row case any dropped skill leaves
/// ([`crate::common::Harness::stage_dropped_skill`]): the row stays because
/// the agent still names it, and it reads as empty since nothing ships
/// under the name any more, so the document the home copy holds for it, and
/// the run directory's link resolves to, is blank.
#[tokio::test]
async fn an_old_staffing_on_pull_request_reads_as_empty() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let cast = h.active_cast().await;
    h.stage_dropped_skill(&cast.develop().id, "pull-request", 2)
        .await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    h.notify(&cast.task.id);
    let develop = h.step_session(&cast.task, "develop").await;

    assert_eq!(
        std::fs::read_to_string(skill_file(&h, &develop, "pull-request")).unwrap(),
        "",
        "an old staffing on pull-request does not read the removed skill"
    );
    assert!(
        !std::fs::read_to_string(skill_file(&h, &develop, "coding"))
            .unwrap()
            .is_empty(),
        "the column's own skill is read whole beside it"
    );
}

/// An open of the database is what an upgrade runs. It leaves the text that a
/// user wrote over a shipped skill, and a reset still gives the new shipped
/// text.
#[tokio::test]
async fn an_edited_skill_survives_the_upgrade() {
    let h = harness().await;
    for name in ["spec-writing", ORCHESTRATION_SKILL] {
        let mine = format!("---\nname: {name}\ndescription: mine\n---\n\nMy own rules.\n");
        let _: SkillDto = h
            .json(
                put_json(
                    &format!("/v1/skills/{name}"),
                    serde_json::json!({"document": mine}),
                ),
                StatusCode::OK,
            )
            .await;

        Store::open(h.dir.path().join("test.db")).await.unwrap();

        let kept: SkillDto = h.get(&format!("/v1/skills/{name}")).await;
        assert_eq!(kept.document, mine);
        assert!(kept.builtin && !kept.document_is_default, "{name}");
        let reset: SkillDto = h
            .json(
                post(&format!("/v1/skills/{name}/document/reset")),
                StatusCode::OK,
            )
            .await;
        assert_eq!(reset.document, default_skill_document(name).unwrap());
    }
}

/// A dropped skill stays, with no text, while an agent of an unfinished task
/// loads it. The first open after the task ends takes out the staffing and the
/// row, and the task keeps its other skills (skills-and-staffed-agents,
/// "Dropped row that an unfinished task loads" and "Staffing of an ended task
/// on a dropped skill").
#[tokio::test]
async fn a_dropped_skill_stays_while_a_task_loads_it() {
    let h = harness().await;
    let cast = h.cast().await;
    h.stage_dropped_skill(&cast.develop().id, "pull-request", 2)
        .await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let database = h.dir.path().join("test.db");

    Store::open(&database).await.unwrap();

    let kept: SkillDto = h.get("/v1/skills/pull-request").await;
    assert!(kept.builtin);
    assert_eq!(kept.document, "");

    h.store
        .transition_task(
            &cast.task.id,
            TaskStatus::Finished,
            Actor::Daemon,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();
    Store::open(&database).await.unwrap();

    h.error(get("/v1/skills/pull-request"), StatusCode::NOT_FOUND)
        .await;
    let task: TaskDto = h.get(&format!("/v1/tasks/{}", cast.task.id)).await;
    assert_eq!(task.agents[0].skills, ["coding", "merge"]);
}

/// The system prompt of a seat is Ariadne's own and says nothing about the
/// work: what an agent can do arrives as an index of its skills, one line
/// each, with the document left on disk for the agent to read when it needs
/// it.
#[test]
fn a_seat_prompt_carries_only_what_the_seat_owes() {
    for seat in Seat::ALL {
        let prompt = default_system_prompt(seat);
        for shipped in &BUILTIN_SKILLS {
            assert!(
                !prompt.contains(shipped.document),
                "the {} prompt carries the {} document",
                seat.as_str(),
                shipped.name
            );
        }
    }
}

/// `specification` is a scope of a skill: the shipped `openspec` has it, and a
/// skill of the user's own can name it (http-api-event-stream-and-usage,
/// "Specification scope of a skill"). A skill that names no scope has none.
#[tokio::test]
async fn a_skill_takes_the_specification_scope() {
    let h = harness().await;
    let create = |body| post_json("/v1/skills", body);
    let document = "---\nname: ours\ndescription: ours\n---\n";
    let _: SkillDto = h
        .json(
            create(serde_json::json!(
                {"name": "ours", "document": document, "scope": "specification"}
            )),
            StatusCode::CREATED,
        )
        .await;
    let _: SkillDto = h
        .json(
            create(serde_json::json!({"name": "plain", "document": document})),
            StatusCode::CREATED,
        )
        .await;
    h.error(
        create(serde_json::json!({"name": "odd", "document": document, "scope": "odd"})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;

    let listed: serde_json::Value = h.get("/v1/skills").await;
    let scope_of = |name: &str| {
        let skills = listed.as_array().unwrap();
        skills.iter().find(|s| s["name"] == name).unwrap()["scope"].clone()
    };
    assert_eq!(scope_of("openspec"), "specification");
    assert_eq!(scope_of("ours"), "specification");
    assert_eq!(scope_of("coding"), "produce");
    assert!(scope_of("plain").is_null());
}

/// A skill that the saved subflow of an open task names stays, also before a
/// subtask loads it. The end of the task frees it
/// (skills-and-staffed-agents, "Delete of a skill that a task names").
#[tokio::test]
async fn a_skill_that_saved_steps_name_stays() {
    use crate::subtasks::task_on;
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    h.store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: mine\n---\n".into(),
        })
        .await
        .unwrap();
    let document = "name: skilled-fan
steps:
  - id: plan
    title: Plan
    subflow:
      - id: build
        title: Build
        skills: [api-design]
  - id: validate
    title: Validate
";
    let task = task_on(&h, "skilled-fan", document, &["plan", "validate"]).await;
    session_at(&h, &task, "plan").await;

    let refused = h
        .error(delete("/v1/skills/api-design"), StatusCode::CONFLICT)
        .await;
    assert!(refused.error.message.contains("saved steps"), "{refused:?}");

    let _: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", task.id)),
            StatusCode::OK,
        )
        .await;
    // The workflow names the skill too, and the saved steps are a copy of
    // it. With the workflow gone, only the ended task names the skill.
    let (status, said) = h.send(delete("/v1/workflows/skilled-fan")).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&said)
    );
    let (status, said) = h.send(delete("/v1/skills/api-design")).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&said)
    );
}
