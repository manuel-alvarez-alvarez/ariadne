//! The daemon's integration tests, as one test binary.
//!
//! Each module was a binary of its own once, and every one of them compiled
//! `common` again and linked the whole daemon again: a change to the daemon
//! rebuilt and relinked 31 binaries. One binary compiles `common` once and
//! links once. nextest still runs each test in a process of its own, so no
//! test shares state with another.
//!
//! A new file under this directory is a test only when it is named here.

mod coding_models;
mod common;

mod acp_console;
mod acp_discovery;
mod acp_items;
mod acp_runtime;
mod acp_state;
mod acp_terminal;
mod adapters;
mod agent_install;
mod agent_set_sync;
mod agent_starts;
mod agents;
mod ai_gateways;
mod ai_permissions;
mod ai_permissions_decisions;
mod approvals;
mod attachments;
mod attention;
mod auto_switch;
mod converted_goals;
mod dashboards;
mod default_mode;
mod docs;
mod doctor;
mod ended_tasks;
mod events;
mod explanations;
mod failure_diagnosis;
mod far_subtasks;
mod far_tasks;
mod far_trees;
mod fleet_state;
mod forge_host_limit;
mod forge_integration;
mod forge_rate_limit;
mod goal_completion;
mod goal_delete;
mod goal_planning;
mod goal_repositories;
mod home_skills;
mod host_health;
mod host_load;
mod host_queries;
mod host_reconnect;
mod host_sync;
mod hosts;
mod issues;
mod learned_permissions;
mod link_stream;
mod linked_goals;
mod logs;
mod managers;
mod metrics;
mod missing_base;
mod model_ranking;
mod models;
mod named_base;
mod parallel_steps;
mod pins;
mod plan_approval;
mod plan_documents;
mod plan_review;
mod portable_config;
mod posts;
mod prices;
mod prompts;
mod relay;
mod remote_tasks;
mod repositories;
mod resume;
mod scheduler_attention;
mod scheduler_dependencies;
mod seat_brief;
mod send_now;
mod session_choices;
mod session_list;
mod shutdown;
mod skill_documents;
mod specification_flow;
mod ssh_forward;
mod stacked_dependencies;
mod stub_lifetime;
mod subagents;
mod subtask_landing;
mod subtasks;
mod switch;
mod task_branches;
mod task_browse;
mod task_delete;
mod task_failure;
mod task_list;
mod task_moves;
mod telemetry_query;
mod titles;
mod trajectory;
mod trajectory_acp;
mod transcript_usage;
mod unknown_fields;
mod usage_cost;
mod workflows;

mod kept_requests;
mod pull_request_babysit;
mod pull_request_base_fetch;
mod pull_request_detail_skip;
mod pull_request_keep_retry;
mod pull_request_lists;
mod pull_request_panel;
mod pull_request_reviews;
mod pull_requests;
mod questions;

mod tunnel;
mod webhooks;

mod workflow_pull_request;
mod workflow_steps;

mod place;
mod placement;

mod acp_recovery;

mod standalone_tasks;
