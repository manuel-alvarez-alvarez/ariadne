//! Axum application: routes, shared state, OpenAPI document.

pub use events::{ingest_event, ingest_relay_event};

mod ai_gateways;
mod attachments;
mod attention;
mod browse;
mod caller;
mod catalog;
mod channel;
pub(crate) mod classify;
mod config;
mod console;
pub(crate) mod convert;
mod dashboards;
mod doctor;
mod error;
pub(crate) mod events;
mod explanations;
mod fleet;
mod forge;
mod goals;
mod hosts;
mod issues;
mod logs;
pub(crate) mod moves;
mod permissions;
mod pins;
pub mod placement;
pub mod placer;
mod plan_documents;
mod posts;
mod prices;
pub(crate) use posts::{agent_sender, step_orchestrator};
pub(crate) use source_sessions::FarScope;
pub(crate) mod pull_requests;
mod query;
mod questions;
use query::QueryRoutes;
mod remote_tasks;
mod repositories;
mod sessions;
mod skills;
mod source_sessions;
pub(crate) mod source_tasks;
mod sse;
mod steps;
mod stream;
mod tasks;
mod terminal;
mod trajectory;
mod workflows;

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat, Utc};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tower_http::cors::{AllowOrigin, CorsLayer};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use ariadne_api::stream::HeartbeatDto;
use ariadne_api::{HealthResponse, SESSION_HEADER, VersionResponse};
use ariadne_store::Store;

use crate::acp_discovery::AgentRegistry;
pub(crate) use catalog::models::add_rank as add_model_rank;
use catalog::{acp_agents, agents, models};

use crate::ai_permissions::AiPermissions;
use crate::bus::EventBus;
use crate::launcher::Launcher;
use crate::scheduler::SchedEvent;
use crate::telemetry::LogStream;

/// Shared handler state.
#[derive(Clone)]
pub struct AppState {
    pub forge_poll: crate::forge::poll::ForgePoll,
    pub store: Store,
    /// Monotonic, so uptime is immune to the clock being set.
    pub started_at: Instant,
    /// The same moment as wall-clock time, which is the only one that can be
    /// written down: the heartbeat tells clients which daemon they are on.
    pub started_at_utc: DateTime<Utc>,
    pub launcher: Arc<Launcher>,
    /// Present once the scheduler is running; handlers poke it after writes.
    pub sched_tx: Option<mpsc::UnboundedSender<SchedEvent>>,
    /// Fan-out of domain events to `/v1/events/stream` subscribers.
    pub events: EventBus,
    /// The telemetry database: every log record and metric sample (telemetry).
    pub telemetry_store: ariadne_store::telemetry::TelemetryStore,
    /// Live feed of new log records, fed by the telemetry log exporter;
    /// `/v1/logs/stream` follows it after its opening snapshot.
    pub log_stream: LogStream,
    /// The token prices of the models (model-prices).
    pub prices: crate::prices::Prices,
    /// ACP commands and their cached discovery snapshot.
    pub agent_registry: AgentRegistry,
    /// the model's settings, its Python check and its install
    /// (the-ai-permission-mode).
    pub ai_permissions: AiPermissions,
    /// The webhook tunnel and its switch (webhooks-and-tunnel).
    pub tunnel: crate::forge::tunnel::Tunnel,
    /// The configured hosts and the forward of each `ssh://` one (hosts).
    pub hosts: crate::hosts::Hosts,
    /// The fleet state that each source daemon pushed to this daemon
    /// (daemon-link).
    pub fleet: Arc<crate::fleet::FleetStates>,
    /// One lock per pull request a reply posts to (pull-requests): held from
    /// before the once check through the forge call, so two replies racing for
    /// the same comment cannot both read it unanswered before either is stored.
    pub reply_locks: pull_requests::ReplyLocks,
    /// One lock per goal, serializing plan document review starts against user
    /// saves and approval commits (plan-documents, "User save during a review",
    /// "User approval during a review").
    pub plan_locks: plan_documents::PlanLocks,
    /// The recent fetches of base branches that the reads of pull requests
    /// share (pull-requests).
    pub base_fetches: crate::base_fetch::BaseFetches,
    /// Held from the choice of a task's host until the task has it, so each
    /// choice counts the tasks placed before it (hosts).
    pub placement: std::sync::Arc<tokio::sync::Mutex<()>>,
    /// The open event streams of source daemons, which carry the posts of
    /// worker agents to the source orchestrator (posts-to-a-session).
    pub source_posts: crate::source_posts::SourcePosts,
    /// The ring that each link stream of a source reads (daemon-link).
    pub link: crate::link::Ring,
    /// Cancelled when shutdown starts: every open event stream ends then, so
    /// the HTTP drain does not wait on a client that never hangs up
    /// (install-service-and-release).
    pub closing: tokio_util::sync::CancellationToken,
    /// The trajectory hub of each session that someone follows (trajectory).
    pub trajectories: trajectory::Trajectories,
    /// The ranking of the unranked models that a refresh starts
    /// (models-effort-and-pins).
    pub model_ranking: crate::model_ranking::ModelRanking,
}

impl AppState {
    /// Who this daemon is, for the `heartbeat` control event.
    fn heartbeat(&self) -> HeartbeatDto {
        HeartbeatDto {
            version: env!("CARGO_PKG_VERSION").into(),
            started_at: self
                .started_at_utc
                .to_rfc3339_opts(SecondsFormat::Millis, true),
            cursor: None,
        }
    }

    /// Poke the scheduler, if one is running. Whether an event is worth
    /// acting on is its decision, not the handler's.
    fn wake(&self, event: SchedEvent) {
        if let Some(tx) = &self.sched_tx {
            let _ = tx.send(event);
        }
    }

    pub(crate) fn notify_scheduler(&self, task_id: &str) {
        self.wake(SchedEvent::TaskChanged(task_id.to_string()));
    }

    pub(crate) fn notify_scheduler_session(&self, session_id: &str) {
        self.wake(SchedEvent::SessionEvent(session_id.to_string()));
    }

    pub fn notify_scheduler_goal(&self, goal_id: &str) {
        self.wake(SchedEvent::GoalChanged(goal_id.to_string()));
    }

    pub(crate) fn notify_scheduler_pull_request(&self, pull_request_id: &str) {
        self.wake(SchedEvent::PullRequestChanged(pull_request_id.to_string()));
    }
}

#[derive(OpenApi)]
#[openapi(
    modifiers(&QueryRoutes),
    info(
        title = "Ariadne Daemon API",
        description = "REST API of ariadned, the coding-agent orchestrator daemon.",
        version = env!("CARGO_PKG_VERSION"),
    ),
    paths(
        health,
        config::status, config::apply, config::digest,
        version,
        doctor::report,
        agents::list, agents::update, acp_agents::list, acp_agents::icon, acp_agents::refresh,
        acp_agents::set_status, acp_agents::put_set, acp_agents::install, acp_agents::upgrade, acp_agents::uninstall,
        skills::create, skills::list, skills::get, skills::update, skills::delete,
        skills::reset_document,
        workflows::create, workflows::list, workflows::get, workflows::update,
        workflows::delete, workflows::reset, workflows::parse,
        ai_gateways::default_model, ai_gateways::set_default_model,
        ai_gateways::list, ai_gateways::create, ai_gateways::get, ai_gateways::update, ai_gateways::delete, ai_gateways::set_coding_models, ai_gateways::models,
        fleet::list, fleet::put, hosts::resume_setup, hosts::skip_setup_step, hosts::list_setups, hosts::discard_setup, hosts::inspect_setup, hosts::review_setup, hosts::list, hosts::models, hosts::version, hosts::create, hosts::patch, hosts::delete, hosts::reconnect, hosts::sync, hosts::setup, hosts::setup_status, hosts::update, hosts::update_status, config::maintenance, config::maintenance_status,
        dashboards::create, dashboards::list, dashboards::get, dashboards::update, dashboards::delete, dashboards::reset,
        repositories::create, repositories::clone, repositories::list, repositories::get,
        repositories::update, repositories::delete,
        forge::detect, forge::get_tunnel, forge::set_tunnel,
        issues::list, issues::get,
        pull_requests::list, pull_requests::get, pull_requests::get_by_number, pull_requests::refresh, pull_requests::search,
        pull_requests::comments, pull_requests::comment, pull_requests::reply, pull_requests::resolve,
        pull_requests::escalate,
        pull_requests::keeper_turn,
        pull_requests::diff, pull_requests::submit_review, pull_requests::ask_review, pull_requests::review_round,
        pull_requests::ask_babysit,
        permissions::get, permissions::update,
        permissions::list_learned, permissions::get_learned, permissions::delete_learned,
        permissions::update_learned, permissions::record_learned,
        permissions::test,
        goals::create, goals::set_title, goals::list, goals::get, goals::delete,
        goals::cancel, goals::complete,
        plan_documents::get, plan_documents::save, plan_documents::approve, plan_documents::review,
        tasks::create, tasks::create_standalone, tasks::set_title, tasks::list, tasks::get, tasks::update, tasks::delete,
        remote_tasks::protocol, remote_tasks::read, remote_tasks::create, remote_tasks::revoke, remote_tasks::delete, remote_tasks::authorize, remote_tasks::dependency_failure, remote_tasks::retry_dependency,
        tasks::transition, tasks::cancel, tasks::retry, moves::move_task, tasks::list_transitions,
        posts::post_to_session, posts::post_from_source, browse::diff, browse::tree, browse::file,
        explanations::start_of_task, explanations::of_task, explanations::start_of_pull_request,
        explanations::of_pull_request, explanations::submit,
        browse::pull_request_tree, browse::pull_request_file,
        channel::open_pull_request, steps::complete, steps::fail, steps::approve, steps::send_back,
        sessions::list,
        sessions::get, sessions::kill, sessions::resume, sessions::switch,
        sessions::set_config,
        console::input, console::cancel, console::login, attachments::files,
        console::remove_queued, console::move_queued, console::send_queued,
        questions::list, questions::answer,
        trajectory::snapshot, trajectory::stream, trajectory::steps,
        trajectory::item, trajectory::blob,
        terminal::terminal,
        events::list, stream::stream,
        models::list,
        models::set_enabled,
        models::set_rank,
        models::batch,
        models::ranking,
        models::sync,
        prices::price_table,
        logs::snapshot, logs::stream,
        attention::list,
        attention::dismiss,
    ),
    components(schemas(
        ariadne_api::stream::DomainEvent, ariadne_api::stream::ResyncDto,
        ariadne_api::stream::HeartbeatDto, ariadne_api::stream::LinkDto, ariadne_api::messages::SourcePostDto,
        ariadne_api::fleet::FleetStateDto, ariadne_api::fleet::FleetSourceDto, ariadne_api::fleet::FleetHostDto,
        ariadne_api::fleet::FleetGoalDto, ariadne_api::fleet::FleetTaskDto, ariadne_api::fleet::ReceivedFleetStateDto,
        ariadne_api::fleet::FleetStatesResponse,
        ariadne_api::ai_gateways::AiGatewayDto, ariadne_api::ai_gateways::CreateAiGatewayRequest,
        ariadne_api::ai_gateways::UpdateAiGatewayRequest, ariadne_api::ai_gateways::SetCodingModelsRequest, ariadne_api::ai_gateways::AiGatewayModelDto,
        ariadne_api::ai_gateways::AiGatewayModelsResponse, ariadne_api::ai_gateways::DecisionModelDto,
        ariadne_api::hosts::HostColor, hosts::CreateHost, hosts::PatchHost,
        ariadne_api::hosts::HostDto, ariadne_api::hosts::HostKind, ariadne_api::hosts::HostStatus,
        ariadne_api::hosts::ConfigSyncDto, ariadne_api::hosts::PortableConfigDto,
        ariadne_api::hosts::PortableAgentDto, ariadne_api::hosts::SyncDigestDto, ariadne_api::hosts::HostSyncDto, ariadne_api::hosts::SyncProblemDto, ariadne_api::hosts::SyncProblemKind, ariadne_api::hosts::SyncState,
        ariadne_api::hosts::MissingRepositoryDto, ariadne_api::hosts::SkippedAgentDto,
        ariadne_api::hosts::HostStatsDto, ariadne_api::hosts::HostPressureDto,
        ariadne_api::hosts::PressureLevel, ariadne_api::hosts::HostLimitsDto,
        ariadne_api::hosts::HostLimitDto,
        ariadne_api::events::AgentEventDto, ariadne_api::events::AgentEventSummaryDto,
        ariadne_api::events::EventOrder, ariadne_api::events::PermissionReplyDto,
        ariadne_api::logs::LogLineDto, ariadne_api::logs::LogSnapshotResponse,
        ariadne_api::attention::AttentionListDto, ariadne_api::attention::AttentionItemDto,
        ariadne_api::attention::AttentionProducer, ariadne_api::attention::AttentionCause,
        ariadne_api::attention::AttentionSubjectDto,
        ariadne_api::attention::AttentionSubjectKind, ariadne_api::attention::AttentionTarget,
        ariadne_api::sessions::QuestionDto, ariadne_api::sessions::QuestionAction,
        ariadne_api::sessions::MoveQueuedMessageRequest,
        ariadne_api::sessions::AnswerQuestionRequest,
        ariadne_api::sessions::TerminalClientMessage, ariadne_api::sessions::TerminalKey,
        ariadne_api::sessions::TerminalModifier, ariadne_api::sessions::TerminalMouse,
        ariadne_api::sessions::TerminalServerMessage,
        ariadne_api::trajectory::TrajectorySnapshotDto, ariadne_api::trajectory::TrajectoryUpdateDto,
        ariadne_api::trajectory::TrajectoryOpDto, ariadne_api::trajectory::TrajectoryStepsDto,
        ariadne_api::trajectory::StepDto, ariadne_api::trajectory::ContentBlockDto,
        ariadne_api::trajectory::ToolCallDetailDto, ariadne_api::trajectory::ToolDetailDto,
    )),
    tags(
        (name = "system", description = "Daemon health and metadata"),
        (name = "agents", description = "Per-agent launch configuration: the flags behind each registry command"),
        (name = "acp-agents", description = "The ACP agent registry: what is installed, configured or in the index, and what discovery found"),
        (name = "skills", description = "The documents an agent loads to do one kind of work"),
        (name = "workflows", description = "The kanban of columns a task is staged through"),
        (name = "hosts", description = "The daemons a client can address: this one and the configured others"),
        (name = "ai-gateways", description = "The OpenAI-compatible AI gateways and the models each one lists"),
        (name = "dashboards", description = "Editable Perses dashboards"),
        (name = "repositories", description = "Git repositories registered with the daemon"),
        (name = "permissions", description = "The AI permission model: the local model the `ai` permission mode answers with"),
        (name = "goals", description = "Goals and their plans"),
        (name = "pull-requests", description = "The tracked pull request ledger"),
        (name = "issues", description = "Open issues read from enabled forges"),
        (name = "tasks", description = "Tasks, transitions, and what their agents say"),
        (name = "explanations", description = "Guided walkthroughs of a change, each written by a fresh explainer session"),
        (name = "sessions", description = "Agent sessions, and the console each one is driven through"),
        (name = "events", description = "Agent events the ACP runtime reports, and the live domain-event stream"),
        (name = "models", description = "The model catalog discovery found each registry agent offering"),
        (name = "logs", description = "The daemon's own process log"),
        (name = "attention", description = "The authoritative list of what needs a human now"),
    )
)]
struct ApiDoc;

fn openapi_json() -> &'static str {
    static DOC: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        serde_json::to_string(&ApiDoc::openapi()).expect("OpenAPI document serializes")
    });
    &DOC
}

async fn serve_openapi() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        openapi_json(),
    )
}

/// Build the daemon router.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/v1/pull-requests", get(pull_requests::list))
        .route("/v1/pull-requests/refresh", post(pull_requests::refresh))
        .route("/v1/pull-requests/{id}", get(pull_requests::get))
        .route(
            "/v1/repositories/{id}/pull-requests/{number}",
            get(pull_requests::get_by_number),
        )
        .route(
            "/v1/repositories/{id}/pull-requests/search",
            get(pull_requests::search),
        )
        .route(
            "/v1/pull-requests/{id}/comments",
            get(pull_requests::comments),
        )
        .route(
            "/v1/pull-requests/{id}/comments/{comment_id}",
            get(pull_requests::comment),
        )
        .route(
            "/v1/pull-requests/{id}/comments/{comment_id}/reply",
            post(pull_requests::reply),
        )
        .route(
            "/v1/pull-requests/{id}/comments/{comment_id}/resolve",
            post(pull_requests::resolve),
        )
        .route(
            "/v1/pull-requests/{id}/comments/{comment_id}/escalate",
            post(pull_requests::escalate),
        )
        .route("/v1/pull-requests/{id}/diff", get(pull_requests::diff))
        .route(
            "/v1/pull-requests/{id}/explanations",
            post(explanations::start_of_pull_request),
        )
        .route(
            "/v1/pull-requests/{id}/explanation",
            get(explanations::of_pull_request),
        )
        .route(
            "/v1/pull-requests/{id}/tree",
            get(browse::pull_request_tree),
        )
        .route(
            "/v1/pull-requests/{id}/files",
            get(browse::pull_request_file),
        )
        .route(
            "/v1/pull-requests/{id}/reviews",
            post(pull_requests::submit_review),
        )
        .route(
            "/v1/repositories/{id}/pull-requests/{number}/keeper-turn",
            post(pull_requests::keeper_turn),
        )
        .route(
            "/v1/repositories/{id}/pull-requests/{number}/review-round",
            post(pull_requests::review_round),
        )
        .route(
            "/v1/repositories/{id}/pull-requests/{number}/ariadne-review",
            put(pull_requests::ask_review),
        )
        .route(
            "/v1/repositories/{id}/pull-requests/{number}/ariadne-babysit",
            put(pull_requests::ask_babysit),
        )
        .route(
            "/v1/maintenance",
            get(config::maintenance_status).post(config::maintenance),
        )
        .route(
            "/v1/hosts/{name}/update",
            get(hosts::update_status).post(hosts::update),
        )
        .route("/v1/config/sync", get(config::status).put(config::apply))
        .route("/v1/sync/digest", get(config::digest))
        .route("/v1/health", get(health))
        .route("/v1/version", get(version))
        .route("/v1/doctor", get(doctor::report))
        // agents
        .route("/v1/agents", get(agents::list))
        .route("/v1/agents/{id}", put(agents::update))
        .route("/v1/acp-agents", get(acp_agents::list))
        .route(
            "/v1/acp-agents/installed",
            get(acp_agents::set_status).put(acp_agents::put_set),
        )
        .route("/v1/acp-agents/{id}/icon", get(acp_agents::icon))
        .route("/v1/acp-agents/refresh", post(acp_agents::refresh))
        .route(
            "/v1/acp-agents/{id}/install",
            post(acp_agents::install).delete(acp_agents::uninstall),
        )
        .route("/v1/acp-agents/{id}/upgrade", post(acp_agents::upgrade))
        // skills
        .route("/v1/skills", post(skills::create).get(skills::list))
        .route(
            "/v1/skills/{name}",
            get(skills::get).put(skills::update).delete(skills::delete),
        )
        .route(
            "/v1/skills/{name}/document/reset",
            post(skills::reset_document),
        )
        // workflows
        .route(
            "/v1/workflows",
            post(workflows::create).get(workflows::list),
        )
        .route(
            "/v1/workflows/{name}",
            get(workflows::get)
                .put(workflows::update)
                .delete(workflows::delete),
        )
        .route("/v1/workflows/{name}/reset", post(workflows::reset))
        .route("/v1/workflows/parse", post(workflows::parse))
        .route("/v1/host-setups", get(hosts::list_setups))
        .route("/v1/fleet", get(fleet::list).put(fleet::put))
        .route("/v1/hosts", get(hosts::list).post(hosts::create))
        .route(
            "/v1/hosts/{name}",
            axum::routing::patch(hosts::patch).delete(hosts::delete),
        )
        .route(
            "/v1/hosts/{name}/setup",
            get(hosts::setup_status)
                .post(hosts::setup)
                .delete(hosts::discard_setup),
        )
        .route("/v1/hosts/{name}/setup/resume", post(hosts::resume_setup))
        .route(
            "/v1/hosts/{name}/setup/steps/{step}/skip",
            post(hosts::skip_setup_step),
        )
        .route("/v1/hosts/{name}/setup/inspect", post(hosts::inspect_setup))
        .route("/v1/hosts/{name}/setup/review", post(hosts::review_setup))
        .route("/v1/hosts/{name}/models", get(hosts::models))
        .route("/v1/hosts/{name}/version", get(hosts::version))
        .route("/v1/hosts/{name}/reconnect", post(hosts::reconnect))
        .route("/v1/hosts/{name}/sync", post(hosts::sync))
        .route(
            "/v1/ai-gateways",
            get(ai_gateways::list).post(ai_gateways::create),
        )
        .route(
            "/v1/ai-gateways/{name}",
            get(ai_gateways::get)
                .put(ai_gateways::update)
                .delete(ai_gateways::delete),
        )
        .route(
            "/v1/ai-gateways/{name}/coding-models",
            put(ai_gateways::set_coding_models),
        )
        .route("/v1/ai-gateways/{name}/models", get(ai_gateways::models))
        .route(
            "/v1/decision-model",
            get(ai_gateways::default_model).put(ai_gateways::set_default_model),
        )
        .route(
            "/v1/dashboards",
            post(dashboards::create).get(dashboards::list),
        )
        .route(
            "/v1/dashboards/{name}",
            get(dashboards::get)
                .put(dashboards::update)
                .delete(dashboards::delete),
        )
        .route("/v1/dashboards/{name}/reset", post(dashboards::reset))
        // repositories
        .route(
            "/v1/repositories",
            post(repositories::create).get(repositories::list),
        )
        .route("/v1/repositories/clone", post(repositories::clone))
        .route(
            "/v1/repositories/{id}",
            get(repositories::get)
                .put(repositories::update)
                .delete(repositories::delete),
        )
        .route("/v1/forge/detect", post(forge::detect))
        .route(
            "/v1/forge/tunnel",
            get(forge::get_tunnel).put(forge::set_tunnel),
        )
        .route("/v1/repositories/{id}/issues", get(issues::list))
        .route("/v1/repositories/{id}/issues/{number}", get(issues::get))
        // permissions
        .route(
            "/v1/permissions/ai",
            get(permissions::get).put(permissions::update),
        )
        .route(
            "/v1/permissions/learned",
            get(permissions::list_learned).post(permissions::record_learned),
        )
        .route(
            "/v1/permissions/learned/{id}",
            get(permissions::get_learned)
                .delete(permissions::delete_learned)
                .put(permissions::update_learned),
        )
        .route("/v1/permissions/ai/test", post(permissions::test))
        // goals
        .route("/v1/goals/{id}/title", put(goals::set_title))
        .route("/v1/goals", post(goals::create).get(goals::list))
        .route("/v1/goals/{id}", get(goals::get).delete(goals::delete))
        .route("/v1/goals/{id}/cancel", post(goals::cancel))
        .route("/v1/goals/{id}/complete", post(goals::complete))
        .route(
            "/v1/goals/{id}/plan",
            get(plan_documents::get).put(plan_documents::save),
        )
        .route("/v1/goals/{id}/plan/approve", post(plan_documents::approve))
        .route("/v1/goals/{id}/plan/review", post(plan_documents::review))
        .route("/v1/goals/{goal_id}/tasks", post(tasks::create))
        // tasks
        .route("/v1/tasks/{id}/title", put(tasks::set_title))
        .route("/v1/tasks", get(tasks::list).post(tasks::create_standalone))
        .route(
            "/v1/tasks/{id}",
            get(tasks::get).patch(tasks::update).delete(tasks::delete),
        )
        .route("/v1/remote-tasks/protocol", get(remote_tasks::protocol))
        .route("/v1/remote-tasks/read", post(remote_tasks::read))
        .route(
            "/v1/remote-tasks/{id}",
            put(remote_tasks::create).delete(remote_tasks::delete),
        )
        .route(
            "/v1/remote-tasks/{id}/authorize",
            post(remote_tasks::authorize),
        )
        .route(
            "/v1/tasks/{id}/transitions",
            post(tasks::transition).get(tasks::list_transitions),
        )
        .route(
            "/v1/remote-tasks/{id}/dependency-failure",
            post(remote_tasks::dependency_failure),
        )
        .route(
            "/v1/remote-tasks/{id}/retry-dependency",
            post(remote_tasks::retry_dependency),
        )
        .route("/v1/remote-tasks/{id}/revoke", post(remote_tasks::revoke))
        .route("/v1/tasks/{id}/cancel", post(tasks::cancel))
        .route("/v1/tasks/{id}/retry", post(tasks::retry))
        .route("/v1/tasks/{id}/move", post(moves::move_task))
        .route("/v1/tasks/{id}/posts", post(posts::post_to_session))
        .route("/v1/remote-tasks/{id}/posts", post(posts::post_from_source))
        .route("/v1/tasks/{id}/diff", get(browse::diff))
        .route("/v1/tasks/{id}/tree", get(browse::tree))
        .route("/v1/tasks/{id}/files", get(browse::file))
        .route(
            "/v1/tasks/{id}/explanations",
            post(explanations::start_of_task),
        )
        .route("/v1/tasks/{id}/explanation", get(explanations::of_task))
        .route("/v1/explanations/{id}", put(explanations::submit))
        .route("/v1/tasks/{id}/step/complete", post(steps::complete))
        .route("/v1/tasks/{id}/step/fail", post(steps::fail))
        .route("/v1/tasks/{id}/approve", post(steps::approve))
        .route("/v1/tasks/{id}/send-back", post(steps::send_back))
        .route(
            "/v1/tasks/{id}/pull-request",
            post(channel::open_pull_request),
        )
        // sessions
        .route("/v1/sessions", get(sessions::list))
        .route("/v1/sessions/{id}", get(sessions::get))
        .route("/v1/sessions/{id}/kill", post(sessions::kill))
        .route("/v1/sessions/{id}/resume", post(sessions::resume))
        .route("/v1/sessions/{id}/switch", post(sessions::switch))
        .route("/v1/sessions/{id}/config", post(sessions::set_config))
        .route(
            "/v1/sessions/{id}/console/input",
            post(console::input).layer(DefaultBodyLimit::max(attachments::MAX_INPUT_BODY)),
        )
        .route("/v1/sessions/{id}/console/files", get(attachments::files))
        .route("/v1/sessions/{id}/console/login", post(console::login))
        .route(
            "/v1/sessions/{id}/console/queue/{message_id}",
            delete(console::remove_queued),
        )
        .route(
            "/v1/sessions/{id}/console/queue/{message_id}/move",
            post(console::move_queued),
        )
        .route(
            "/v1/sessions/{id}/console/queue/{message_id}/send",
            post(console::send_queued),
        )
        .route("/v1/sessions/{id}/questions", get(questions::list))
        .route("/v1/sessions/{id}/trajectory", get(trajectory::snapshot))
        .route(
            "/v1/sessions/{id}/trajectory/stream",
            get(trajectory::stream),
        )
        .route(
            "/v1/sessions/{id}/trajectory/turns/{turn_id}/steps",
            get(trajectory::steps),
        )
        .route(
            "/v1/sessions/{id}/trajectory/items/{item_id}",
            get(trajectory::item),
        )
        .route(
            "/v1/sessions/{id}/trajectory/blobs/{event_id}/{index}",
            get(trajectory::blob),
        )
        .route(
            "/v1/sessions/{id}/questions/{question_id}/answer",
            post(questions::answer),
        )
        .route("/v1/sessions/{id}/console/cancel", post(console::cancel))
        .route(
            "/v1/sessions/{id}/console/terminal",
            get(terminal::terminal),
        )
        // models
        .route("/v1/models", get(models::list))
        .route("/v1/models/enabled", put(models::set_enabled))
        .route("/v1/models/rank", put(models::set_rank))
        .route("/v1/models/ranking", get(models::ranking))
        .route("/v1/models/batch", put(models::batch))
        .route("/v1/models/sync", put(models::sync))
        .route("/v1/prices", get(prices::price_table))
        // daemon logs
        .route("/v1/logs", get(logs::snapshot))
        .route("/v1/logs/stream", get(logs::stream))
        .merge(query::routes())
        // attention
        .route("/v1/attention", get(attention::list))
        .route("/v1/attention/{id}/dismiss", post(attention::dismiss))
        // events
        .route("/v1/events", get(events::list))
        .route("/v1/events/stream", get(stream::stream))
        // debug spawn (manual agent launch until the scheduler lands)
        .route("/internal/spawn", post(sessions::debug_spawn))
        // docs (build and serialize the OpenAPI spec lazily on first read so
        // daemon startup and tests that never read `/api-docs/openapi.json` do
        // not pay for constructing the entire schema graph eagerly)
        .route("/api-docs/openapi.json", get(serve_openapi))
        .merge(
            SwaggerUi::new("/docs")
                .config(utoipa_swagger_ui::Config::from("/api-docs/openapi.json")),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            source_tasks::forward,
        ))
        .layer(middleware::from_fn_with_state(
            state.closing.clone(),
            end_streams_on_close,
        ))
        .with_state(state)
        .layer(compression())
        .layer(middleware::from_fn(record_request_duration))
}

/// The answer of a request that accepts `gzip`: a JSON body of 1 KiB or
/// more is compressed. Below that the gain is small. An event stream is
/// never compressed (daemon-link, "Event streams uncompressed").
fn compression()
-> tower_http::compression::CompressionLayer<impl tower_http::compression::Predicate> {
    use tower_http::compression::predicate::{Predicate, SizeAbove};
    #[derive(Clone)]
    struct Json;
    impl Predicate for Json {
        fn should_compress<B>(&self, response: &Response<B>) -> bool
        where
            B: axum::body::HttpBody,
        {
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.starts_with("application/json"))
        }
    }
    tower_http::compression::CompressionLayer::new()
        .no_br()
        .no_deflate()
        .no_zstd()
        .compress_when(SizeAbove::new(1024).and(Json))
}

/// End an event stream when shutdown starts. Its body otherwise lasts as
/// long as its client stays, and the HTTP drain waits on every open body.
/// A response that is not a stream is left whole.
async fn end_streams_on_close(
    State(closing): State<tokio_util::sync::CancellationToken>,
    request: Request,
    next: Next,
) -> Response {
    let response = next.run(request).await;
    let stream = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"));
    if !stream {
        return response;
    }
    let (parts, body) = response.into_parts();
    let body = body
        .into_data_stream()
        .take_until(closing.cancelled_owned());
    Response::from_parts(parts, axum::body::Body::from_stream(body))
}

/// Serve `app` on `listener` until `shutdown` resolves, then let the open
/// requests finish for at most `drain`. A connection still open then is
/// left behind, so a client that never hangs up cannot keep the daemon
/// from stopping (install-service-and-release).
pub async fn serve<L>(
    listener: L,
    app: Router,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    drain: std::time::Duration,
) -> std::io::Result<()>
where
    L: axum::serve::Listener,
    L::Addr: std::fmt::Debug,
{
    let stop = tokio_util::sync::CancellationToken::new();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(stop.clone().cancelled_owned())
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return result,
        () = shutdown => stop.cancel(),
    }
    match tokio::time::timeout(drain, server).await {
        Ok(result) => result,
        Err(_) => {
            tracing::warn!(
                ?drain,
                "connections still open after the drain; stopping without them"
            );
            Ok(())
        }
    }
}

/// Measure normal HTTP routes after routing selected their template. Long
/// streams and telemetry ingestion are intentionally not request metrics.
async fn record_request_duration(request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().to_string();
    let path = request.uri().path().to_string();
    let matched = request
        .extensions()
        .get::<MatchedPath>()
        .map(|route| route.as_str().to_string());
    let response = next.run(request).await;
    let excluded = matches!(path.as_str(), "/v1/events/stream" | "/v1/logs/stream")
        || path.contains("/trajectory/stream")
        || path.contains("/console/terminal")
        || ["/otlp/", "/api/v1/", "/loki/"]
            .iter()
            .any(|prefix| path.starts_with(prefix));
    if !excluded && let Some(route) = matched {
        crate::metrics::record_http_request(
            &method,
            &route,
            response.status().as_u16(),
            started.elapsed().as_secs_f64(),
        );
    }
    response
}

/// Build the TCP router: the Host and Origin checks, then CORS.
pub fn tcp_router(state: AppState, configured_origins: &[String]) -> Router {
    let allowed_origins = tcp_origins(configured_origins);
    with_cors(router(state), &allowed_origins).layer(middleware::from_fn(
        move |request: Request, next: Next| {
            let allowed_origins = allowed_origins.clone();
            async move { guard_tcp_request(request, next, &allowed_origins).await }
        },
    ))
}

/// Build the socket router with Host and Origin checks, then CORS.
/// Accept the CLI's encoded socket path, including hyperlocal's port zero suffix.
pub fn socket_router(state: AppState, configured_origins: &[String]) -> Router {
    let allowed_origins = tcp_origins(configured_origins);
    with_cors(router(state), &allowed_origins).layer(middleware::from_fn(
        move |request: Request, next: Next| {
            let allowed_origins = allowed_origins.clone();
            async move {
                if let Some(host) = request.headers().get(header::HOST) {
                    let socket_path = host
                        .to_str()
                        .ok()
                        .and_then(|value| {
                            hex::decode(value.strip_suffix(":0").unwrap_or(value)).ok()
                        })
                        .is_some_and(|path| path.starts_with(b"/") && !path.contains(&0));
                    if !is_loopback_host(host) && !socket_path {
                        return error::ApiError::forbidden("the socket refuses this Host header")
                            .into_response();
                    }
                }
                guard_origin(request, next, &allowed_origins).await
            }
        },
    ))
}

fn with_cors(router: Router, allowed_origins: &[HeaderValue]) -> Router {
    router.layer(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(allowed_origins.to_vec()))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ])
            .allow_headers([
                header::CONTENT_TYPE,
                HeaderName::from_static(SESSION_HEADER),
            ]),
    )
}

const BUILTIN_TCP_ORIGINS: &[&str] = &[
    "tauri://localhost",
    "http://tauri.localhost",
    "http://localhost:1420",
    "http://127.0.0.1:1420",
];

fn tcp_origins(configured_origins: &[String]) -> Vec<HeaderValue> {
    BUILTIN_TCP_ORIGINS
        .iter()
        .copied()
        .chain(configured_origins.iter().map(String::as_str))
        .map(|origin| origin.parse().expect("Config validates TCP origins"))
        .collect()
}

async fn guard_tcp_request(
    request: Request,
    next: Next,
    allowed_origins: &[HeaderValue],
) -> Response {
    if !request
        .headers()
        .get(header::HOST)
        .is_some_and(is_loopback_host)
    {
        return error::ApiError::forbidden("the TCP listener only serves loopback Host headers")
            .into_response();
    }
    guard_origin(request, next, allowed_origins).await
}

async fn guard_origin(request: Request, next: Next, allowed_origins: &[HeaderValue]) -> Response {
    if let Some(origin) = request.headers().get(header::ORIGIN)
        && !allowed_origins.iter().any(|allowed| allowed == origin)
    {
        return error::ApiError::forbidden("the daemon does not allow this Origin").into_response();
    }

    next.run(request).await
}

fn is_loopback_host(host: &HeaderValue) -> bool {
    let Ok(host) = host.to_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    ["localhost", "127.0.0.1", "[::1]"].into_iter().any(|name| {
        host == name
            || host
                .strip_prefix(&format!("{name}:"))
                .is_some_and(|port| port.parse::<u16>().is_ok())
    })
}

/// Daemon liveness probe.
#[utoipa::path(get, path = "/v1/health", tag = "system",
    responses((status = 200, description = "Daemon is healthy", body = HealthResponse)))]
async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let (stats, pressure) = state.launcher.cfg.load.latest();
    Json(HealthResponse {
        status: "ok".into(),
        uptime_secs: state.started_at.elapsed().as_secs(),
        pid: Some(std::process::id()),
        stats,
        pressure,
    })
}

/// Daemon name and version.
#[utoipa::path(get, path = "/v1/version", tag = "system",
    responses((status = 200, description = "Daemon version", body = VersionResponse)))]
pub(super) async fn version(State(s): State<AppState>) -> Json<VersionResponse> {
    Json(VersionResponse {
        name: "ariadned".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        release_repository: s.launcher.cfg.build.repository.clone(),
        release_target: option_env!("ARIADNE_RELEASE_TARGET").map(String::from),
        release_prefix: s
            .launcher
            .cfg
            .build
            .repository
            .as_ref()
            .and_then(|_| crate::build::release_prefix(&s.launcher.cfg.root)),
    })
}
