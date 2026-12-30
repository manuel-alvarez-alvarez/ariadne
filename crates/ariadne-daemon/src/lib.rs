//! Daemon internals, exposed as a library so integration tests can exercise
//! the managers directly. The `ariadned` binary is a thin wrapper.

pub mod acp;
mod acp_calls;
pub mod acp_discovery;
mod acp_index;
pub(crate) mod acp_questions;
mod acp_queue;
mod acp_schema;
pub mod acp_sessions;
pub(crate) mod acp_subagents;
mod acp_transport;
pub mod agent_install;
pub mod agents;
mod ai_gateways;
pub mod ai_permissions;
pub mod attention;
pub mod base_fetch;
pub mod branch;
pub mod build;
pub mod bus;
pub mod checkpoint;
pub mod config;
pub mod failure_diagnosis;
pub mod far;
pub mod fleet;
pub mod forge;
pub mod gitwt;
pub mod host_load;
pub mod hosts;
pub mod http;
mod keyed_lock;
pub mod launcher;
pub(crate) mod learned_key;
pub mod link;
pub mod metrics;
pub mod model_ranking;
pub mod portable;
pub mod prices;
pub mod resource;
pub mod scheduler;
pub(crate) mod sleep;
pub mod socket;
pub mod source_posts;
mod sync_digest;
pub mod telemetry;
pub mod timeouts;
pub(crate) mod trajectory;
pub mod transcript;

pub mod webhooks;

mod skill_bundle;

pub mod place;

pub mod relay_link;

pub mod acp_recovery;

#[cfg(test)]
pub(crate) mod test_store;
