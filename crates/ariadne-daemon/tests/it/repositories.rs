//! Integration tests for the repository endpoints.
//!
//! The contract is that a repository is validated exactly the way a task's
//! repos are — an absolute path into a real git work tree, on a branch the
//! checkout knows, born or not — that the same checkout is registered once per
//! base branch, and that every write reaches the domain-event stream.
//!
//! A repository supplies the workflow for a task created without one.

use crate::common;

use axum::http::StatusCode;

use ariadne_api::repositories::RepositoryDto;
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{Landing, PermissionMode, SpecificationTool};

use common::{delete, get, harness, next_event, post, post_json, put_json, sh};

#[tokio::test]
async fn crud_round_trip_emits_a_fat_event_per_write() {
    let h = harness().await;
    let repo = h.git_repo("repo");
    let mut rx = h.bus.subscribe();

    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "main",
                                   "description": "the toy repo"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.path, repo.display().to_string());
    assert_eq!(created.base_branch, "main");
    assert_eq!(created.description.as_deref(), Some("the toy repo"));

    // Fat payload: the whole DTO, not just an id to refetch. Repositories are
    // global, so the event belongs to no task.
    let event = next_event(&mut rx, |e| e.event.kind() == "repository_created").await;
    assert_eq!(event.task_id, None);
    let DomainEvent::RepositoryCreated(dto) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(dto.id, created.id);
    assert_eq!(dto.base_branch, "main");

    // Listed and readable by id.
    let all: Vec<RepositoryDto> = h.json(get("/v1/repositories"), StatusCode::OK).await;
    assert_eq!(all.len(), 1);
    let one: RepositoryDto = h
        .json(
            get(&format!("/v1/repositories/{}", created.id)),
            StatusCode::OK,
        )
        .await;
    assert_eq!(one.id, created.id);

    // Moving the base branch revalidates it; an empty description clears it.
    let edited: RepositoryDto = h
        .json(
            put_json(
                &format!("/v1/repositories/{}", created.id),
                serde_json::json!({"base_branch": "next", "description": ""}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.path, created.path, "the path is left alone");
    assert_eq!(edited.base_branch, "next");
    assert!(edited.description.is_none());
    let event = next_event(&mut rx, |e| e.event.kind() == "repository_updated").await;
    let DomainEvent::RepositoryUpdated(dto) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(dto.base_branch, "next");

    let (status, _) = h
        .send(delete(&format!("/v1/repositories/{}", created.id)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let event = next_event(&mut rx, |e| e.event.kind() == "repository_deleted").await;
    let DomainEvent::RepositoryDeleted(gone) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(gone.id, created.id);

    h.error(
        get(&format!("/v1/repositories/{}", created.id)),
        StatusCode::NOT_FOUND,
    )
    .await;
}

/// Omitting the base branch takes the repo's checked-out one.
#[tokio::test]
async fn base_branch_defaults_to_the_current_branch() {
    let h = harness().await;
    let repo = h.git_repo("repo");
    sh(&repo, "git checkout -q next");

    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string()}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.base_branch, "next");
    assert!(created.description.is_none());
}

/// A checkout nobody has committed to is a repository like any other: its
/// branch is unborn, named or defaulted, and the first task commits it into
/// existence.
#[tokio::test]
async fn a_repository_with_no_commits_can_be_registered() {
    let h = harness().await;
    let empty = h.at("empty-repo");
    std::fs::create_dir_all(&empty).unwrap();
    sh(&empty, "git init -q -b main");

    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": empty.display().to_string(), "base_branch": "main"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.base_branch, "main");

    // And the same branch is what defaulting finds, since HEAD names it.
    let other = h.at("empty-repo-2");
    std::fs::create_dir_all(&other).unwrap();
    sh(&other, "git init -q -b trunk");
    let defaulted: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": other.display().to_string()}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(defaulted.base_branch, "trunk");
}

#[tokio::test]
async fn create_refuses_a_path_or_branch_it_cannot_use() {
    let h = harness().await;
    let repo = h.git_repo("repo");

    // Relative path.
    let err = h
        .error(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": "relative/repo"}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("must be absolute"),
        "{}",
        err.error.message
    );

    // Absolute, but not a git work tree.
    let not_a_repo = h.dir.path().join("empty");
    std::fs::create_dir_all(&not_a_repo).unwrap();
    h.error(
        post_json(
            "/v1/repositories",
            serde_json::json!({"path": not_a_repo.display().to_string()}),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;

    // A branch the repo does not have.
    let err = h
        .error(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "nope"}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("nope"),
        "the refusal names the branch: {}",
        err.error.message
    );

    // Revision syntax, not a branch name.
    for revision in ["main~1", "HEAD"] {
        let err = h
            .error(
                post_json(
                    "/v1/repositories",
                    serde_json::json!({"path": repo.display().to_string(), "base_branch": revision}),
                ),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(
            err.error.message.contains("not a valid branch name"),
            "{revision}: {}",
            err.error.message
        );
    }
}

/// One registration per checkout and base branch; another branch of the same
/// checkout is a repository of its own.
#[tokio::test]
async fn the_same_path_and_branch_cannot_be_registered_twice() {
    let h = harness().await;
    let repo = h.git_repo("repo");
    let body = serde_json::json!({"path": repo.display().to_string(), "base_branch": "main"});

    let first: RepositoryDto = h
        .json(
            post_json("/v1/repositories", body.clone()),
            StatusCode::CREATED,
        )
        .await;
    h.error(post_json("/v1/repositories", body), StatusCode::CONFLICT)
        .await;

    let other: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "next"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_ne!(other.id, first.id);

    // Editing one onto the other's (path, base_branch) conflicts the same way.
    h.error(
        put_json(
            &format!("/v1/repositories/{}", other.id),
            serde_json::json!({"base_branch": "main"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
}

/// A repository supplies the workflow for a task that does not name one. A
/// repository created without one is on `specification`. A task that does name
/// one keeps it, and an edit of the repository changes neither task: a task
/// saves its steps when it is created.
#[tokio::test]
async fn a_repository_defaults_new_tasks_without_changing_existing_ones() {
    let h = harness().await;
    let first_path = h.git_repo("a");
    let second_path = h.git_repo("z");
    let _: serde_json::Value = h
        .json(
            post_json(
                "/v1/workflows",
                serde_json::json!({"name": "by-request", "document": "name: by-request\nsteps:\n  - id: build\n    title: Build\n  - id: request\n    title: Request\n    session: build\n    gate: request-merged\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({
                    "path": first_path.display().to_string(),
                    "default_workflow": "by-request",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.default_workflow, "by-request");
    let second: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": second_path.display().to_string()}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(
        second.default_workflow, "specification",
        "a repository that names no workflow is on the shipped default"
    );

    let create = async |body: serde_json::Value| -> TaskDto {
        h.json(post_json("/v1/tasks", body), StatusCode::CREATED)
            .await
    };
    let model = common::test_pin().model;
    let defaulted = create(serde_json::json!({
        "title": "Take the default",
        "host": "local",
        "repo_id": created.id,
        "agents": [{"step": "build", "model": model}],
    }))
    .await;
    assert_eq!(defaulted.workflow.as_deref(), Some("by-request"));
    assert_eq!(
        defaulted
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        ["build", "request"],
        "the task exposes the columns of the workflow it took"
    );

    let explicit = create(serde_json::json!({
        "title": "Keep the choice",
        "host": "local",
        "repo_id": created.id,
        "workflow": "develop-review-land",
        "agents": common::staffed(&model),
    }))
    .await;
    assert_eq!(explicit.workflow.as_deref(), Some("develop-review-land"));

    let edited: RepositoryDto = h
        .json(
            put_json(
                &format!("/v1/repositories/{}", created.id),
                serde_json::json!({"default_workflow": "develop-review-land"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.default_workflow, "develop-review-land");

    for (task, workflow) in [
        (&defaulted, "by-request"),
        (&explicit, "develop-review-land"),
    ] {
        let unchanged: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
        assert_eq!(unchanged.workflow.as_deref(), Some(workflow));
    }
}

/// A repository with a task stays, also after the task ended: the task names
/// it (repositories-branches-and-worktrees, "Delete of a repository in use").
#[tokio::test]
async fn a_repository_with_a_task_stays() {
    let h = harness().await;
    let cast = h.cast().await;
    let uri = format!("/v1/repositories/{}", cast.repo.id);
    h.error(delete(&uri), StatusCode::CONFLICT).await;
    let (status, _) = h
        .send(post(&format!("/v1/tasks/{}/cancel", cast.parent.id)))
        .await;
    assert_eq!(status, StatusCode::OK);
    h.error(delete(&uri), StatusCode::CONFLICT).await;

    let (status, _) = h
        .send(delete(&format!("/v1/tasks/{}", cast.parent.id)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h.send(delete(&uri)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A workflow the catalog does not hold is refused by name, on a create and
/// on an update, and the refusal leaves the repository as it was.
#[tokio::test]
async fn an_unknown_default_workflow_is_refused_by_name() {
    let h = harness().await;
    let repo = h.git_repo("repo");

    let err = h
        .error(
            post_json(
                "/v1/repositories",
                serde_json::json!({
                    "path": repo.display().to_string(),
                    "default_workflow": "no-such-workflow",
                }),
            ),
            StatusCode::NOT_FOUND,
        )
        .await;
    assert!(
        err.error.message.contains("no-such-workflow"),
        "the refusal names the workflow: {}",
        err.error.message
    );
    let all: Vec<RepositoryDto> = h.json(get("/v1/repositories"), StatusCode::OK).await;
    assert!(all.is_empty(), "a refused create registers nothing");

    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string()}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let err = h
        .error(
            put_json(
                &format!("/v1/repositories/{}", created.id),
                serde_json::json!({"default_workflow": "no-such-workflow"}),
            ),
            StatusCode::NOT_FOUND,
        )
        .await;
    assert!(
        err.error.message.contains("no-such-workflow"),
        "{}",
        err.error.message
    );
    let kept: RepositoryDto = h.get(&format!("/v1/repositories/{}", created.id)).await;
    assert_eq!(kept.default_workflow, "specification");
}

/// A repository answers its sessions' permission requests with `auto` until
/// someone says otherwise, and an update that names only the mode moves only
/// the mode.
#[tokio::test]
async fn a_repository_carries_its_permission_mode() {
    let h = harness().await;
    let repo = h.git_repo("repo");

    let created: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string()}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.permission_mode, PermissionMode::Auto);

    let learning: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "next",
                                   "permission_mode": "learn"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(learning.permission_mode, PermissionMode::Learn);

    let edited: RepositoryDto = h
        .json(
            put_json(
                &format!("/v1/repositories/{}", created.id),
                serde_json::json!({"permission_mode": "ask"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.permission_mode, PermissionMode::Ask);
    assert_eq!(edited.base_branch, created.base_branch);

    let (status, _) = h
        .send(put_json(
            &format!("/v1/repositories/{}", created.id),
            serde_json::json!({"permission_mode": "sometimes"}),
        ))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Register a fresh checkout of `h` with the other fields of `body`.
async fn registered(h: &common::Harness, body: serde_json::Value) -> RepositoryDto {
    let repo = h.git_repo("repo");
    let mut body = body;
    body["path"] = repo.display().to_string().into();
    h.json(post_json("/v1/repositories", body), StatusCode::CREATED)
        .await
}

/// `PUT /v1/repositories/{id}` with `body`.
async fn edit(h: &common::Harness, id: &str, body: serde_json::Value) -> RepositoryDto {
    h.json(
        put_json(&format!("/v1/repositories/{id}"), body),
        StatusCode::OK,
    )
    .await
}

/// A repository registered with no default workflow is on `specification`.
/// A repository registered or edited with another default has that one
/// (repositories-branches-and-worktrees, "Default workflow of a new
/// repository").
#[tokio::test]
async fn a_new_repository_is_on_specification() {
    let h = harness().await;
    let created = registered(&h, serde_json::json!({})).await;
    assert_eq!(created.default_workflow, "specification");
    let read: RepositoryDto = h.get(&format!("/v1/repositories/{}", created.id)).await;
    assert_eq!(read.default_workflow, "specification");

    let edited = edit(
        &h,
        &created.id,
        serde_json::json!({"default_workflow": "develop-review-land"}),
    )
    .await;
    assert_eq!(edited.default_workflow, "develop-review-land");
    let other = h.git_repo("other");
    let named: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": other.display().to_string(),
                                   "default_workflow": "develop-review-land"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(named.default_workflow, "develop-review-land");
}

#[tokio::test]
async fn a_new_repository_has_the_default_options() {
    let h = harness().await;
    let created = registered(&h, serde_json::json!({})).await;
    assert_eq!(created.landing, Landing::Merge);
    assert_eq!(created.specification, SpecificationTool::Openspec);

    let read: serde_json::Value = h.get(&format!("/v1/repositories/{}", created.id)).await;
    assert_eq!(read["landing"], "merge");
    assert_eq!(read["specification"], "openspec");
}

#[tokio::test]
async fn an_edit_changes_one_option() {
    let h = harness().await;
    let created = registered(&h, serde_json::json!({})).await;
    let mut events = h.bus.subscribe();

    let edited = edit(&h, &created.id, serde_json::json!({"landing": "pr"})).await;
    assert_eq!(edited.landing, Landing::Pr);
    assert_eq!(edited.specification, created.specification);

    let event = next_event(&mut events, |e| e.event.kind() == "repository_updated").await;
    let DomainEvent::RepositoryUpdated(dto) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(dto.landing, Landing::Pr);
    assert_eq!(dto.specification, SpecificationTool::Openspec);
}

#[tokio::test]
async fn an_edit_without_an_option_keeps_it() {
    let h = harness().await;
    let created = registered(
        &h,
        serde_json::json!({"landing": "pr", "specification": "openspec"}),
    )
    .await;
    assert_eq!(created.landing, Landing::Pr);

    let edited = edit(&h, &created.id, serde_json::json!({"description": "new"})).await;
    assert_eq!(edited.description.as_deref(), Some("new"));
    assert_eq!(edited.landing, Landing::Pr);
    assert_eq!(edited.specification, SpecificationTool::Openspec);
}

/// A clone registers the checkout with the options that the request names.
#[tokio::test]
async fn a_clone_takes_the_two_options() {
    let h = harness().await;
    // The checkout is at the destination already, so nothing is cloned.
    let destination = h.launcher.cfg.native_home.join("workspace").join("gadgets");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::rename(h.git_repo("existing"), &destination).unwrap();
    sh(
        &destination,
        "git remote add origin git@github.com:acme/gadgets.git",
    );
    let request = |landing: &str| {
        post_json(
            "/v1/repositories/clone",
            serde_json::json!({
                "url": "git@github.com:acme/gadgets.git", "base_branch": "main",
                "forge_host": "github.com", "owner": "acme", "name": "gadgets",
                "landing": landing,
            }),
        )
    };

    let refused = h.error(request("rebase"), StatusCode::BAD_REQUEST).await;
    assert!(
        refused.error.message.contains("`merge` or `pr`"),
        "{}",
        refused.error.message
    );
    let cloned: RepositoryDto = h.json(request("pr"), StatusCode::CREATED).await;
    assert_eq!(cloned.landing, Landing::Pr);
    assert_eq!(cloned.specification, SpecificationTool::Openspec);
}

#[tokio::test]
async fn an_unknown_option_value_is_refused_with_the_permitted_ones() {
    let h = harness().await;
    let repo = h.git_repo("repo");
    let path = repo.display().to_string();

    for (option, value, permitted) in [
        ("landing", "rebase", "`merge` or `pr`"),
        ("specification", "none", "`openspec`"),
    ] {
        let refused = h
            .error(
                post_json(
                    "/v1/repositories",
                    serde_json::json!({"path": path, option: value}),
                ),
                StatusCode::BAD_REQUEST,
            )
            .await;
        let message = refused.error.message;
        assert!(
            message.contains(value) && message.contains(permitted),
            "{message}"
        );
    }
    let all: Vec<RepositoryDto> = h.get("/v1/repositories").await;
    assert!(all.is_empty(), "a refused create registers nothing");

    let created: RepositoryDto = h
        .json(
            post_json("/v1/repositories", serde_json::json!({"path": path})),
            StatusCode::CREATED,
        )
        .await;
    for (option, value) in [("landing", "rebase"), ("specification", "none")] {
        h.error(
            put_json(
                &format!("/v1/repositories/{}", created.id),
                serde_json::json!({"description": "changed", option: value}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    }
    let kept: RepositoryDto = h.get(&format!("/v1/repositories/{}", created.id)).await;
    assert_eq!(kept.description, None, "a refused edit changes nothing");
    assert_eq!(kept.landing, Landing::Merge);
}

/// The check of the option and the schema that each client reads hold the
/// tools of one table.
#[tokio::test]
async fn the_permitted_tools_come_from_one_table() {
    let h = harness().await;
    let tools: Vec<&str> = SpecificationTool::ALL
        .iter()
        .map(SpecificationTool::as_str)
        .collect();

    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    assert_eq!(
        doc["components"]["schemas"]["SpecificationTool"]["enum"],
        serde_json::json!(tools)
    );

    let created = registered(&h, serde_json::json!({})).await;
    for tool in SpecificationTool::ALL {
        let edited = edit(
            &h,
            &created.id,
            serde_json::json!({"specification": tool.as_str()}),
        )
        .await;
        assert_eq!(edited.specification, tool);
    }
}
