//! How a spawn and a resume are spelled for an ACP agent.
//!
//! - Command: the registry command of the agent the pin names, with the
//!   agent's configured flags behind it
//! - Transport: stable ACP v1 on stdio, spoken by the protocol's Rust SDK
//! - Model and effort: session configuration options with the `model` and
//!   `thought_level` categories
//! - System prompt and skills: the MCP server's instructions, and also the
//!   first turn after a launch or a model switch (006)
//! - MCP: the stdio server in `session/new`, `session/resume`, or
//!   `session/load`
//! - Events: the ACP runtime maps the agent's updates onto the event
//!   vocabulary the daemon ingests
//! - Session id: returned by `session/new` and captured from `session_start`
//! - Resume: `session/resume`, with `session/load` as the protocol fallback

use anyhow::{Context, Result};
use ariadne_core::acp::{self, EnvVariable, LaunchConfig, McpServer};

use super::{SpawnCtx, SpawnPlan, base_env};

/// Plan a fresh spawn: a new agent session, briefed with the initial prompt.
pub fn plan_spawn(ctx: &SpawnCtx) -> Result<SpawnPlan> {
    let prompt = (!(ctx.seat == ariadne_core::Seat::Watchdog && ctx.initial_prompt.is_empty()))
        .then_some(ctx.initial_prompt.as_str());
    plan(ctx, None, prompt)
}

/// Plan a resume of the agent session `internal_id`, with `instruction` as
/// its next prompt. An empty instruction resumes into an idle agent that is
/// told nothing.
pub fn plan_resume(ctx: &SpawnCtx, internal_id: &str, instruction: &str) -> Result<SpawnPlan> {
    plan(
        ctx,
        Some(internal_id),
        (!instruction.is_empty()).then_some(instruction),
    )
}

fn plan(
    ctx: &SpawnCtx,
    resume_session_id: Option<&str>,
    initial_prompt: Option<&str>,
) -> Result<SpawnPlan> {
    let mcp_environment = mcp_env(ctx);
    let config = LaunchConfig {
        version: acp::VERSION,
        system_prompt: ctx.system_prompt.clone(),
        initial_prompt: initial_prompt.map(str::to_string),
        model: ctx.model.clone(),
        effort: ctx.effort.clone(),
        resume_session_id: resume_session_id.map(str::to_string),
        mcp_servers: vec![McpServer {
            name: "ariadne".into(),
            command: ctx.cli_bin.clone(),
            args: vec!["mcp".into(), "serve".into()],
            env: mcp_environment
                .into_iter()
                .map(|(name, value)| EnvVariable { name, value })
                .collect(),
        }],
        plan_mode: ctx.plan_mode,
    };
    write_config(ctx, &config)?;
    Ok(SpawnPlan {
        args: ctx.extra_flags.clone(),
        env: base_env(ctx),
        cwd: ctx.cwd.clone(),
        internal_session_id: resume_session_id.map(str::to_string),
        config,
    })
}

/// The MCP server's environment: the session's own, the supplements of its
/// skills and their index, which the server puts in its instructions after
/// the seat text in that order.
fn mcp_env(ctx: &SpawnCtx) -> Vec<(String, String)> {
    let mut env = base_env(ctx);
    if !ctx.skill_supplements.is_empty() {
        env.push((
            "ARIADNE_SKILL_SUPPLEMENTS".into(),
            ctx.skill_supplements.clone(),
        ));
    }
    if !ctx.skill_index.is_empty() {
        env.push(("ARIADNE_SKILL_INDEX".into(), ctx.skill_index.clone()));
    }
    env
}

/// Write the launch file into the run dir: the record of what the agent was
/// told, pinned to and connected to.
fn write_config(ctx: &SpawnCtx, config: &LaunchConfig) -> Result<()> {
    std::fs::create_dir_all(&ctx.run_dir)
        .with_context(|| format!("creating {}", ctx.run_dir.display()))?;
    let path = ctx.run_dir.join("acp.json");
    std::fs::write(&path, serde_json::to_string_pretty(config)?)
        .with_context(|| format!("writing {}", path.display()))
}
