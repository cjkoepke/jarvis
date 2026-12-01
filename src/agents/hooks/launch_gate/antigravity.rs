use super::session::{Pick, Session};
use super::tiers::Tier;
use super::Asking;
use crate::agents::antigravity::Antigravity;
use crate::agents::hooks::{HookInput, Provider, Reply, Trigger};
use crate::standards::Standards;
use anyhow::Result;

/// `run_workflow` runs a script that starts agents, and `swarm` adds workers when `action` is
/// `add`. Antigravity matches a tool's whole name.
pub const PROVIDER: Provider = Provider {
    agent: &Antigravity,
    triggers: &[Trigger {
        event: "PreToolUse",
        matcher: Some("invoke_subagent|run_workflow|swarm"),
    }],
    reply: hold,
};

fn hold(standards: &Standards) -> Result<Reply> {
    super::hold(
        standards,
        &Asking {
            instruction: super::ask_for_a_typed_tier,
            owners_pick,
            gates_call,
        },
    )
}

fn gates_call(input: &HookInput) -> bool {
    if input.tool_name.as_deref() != Some("swarm") {
        return true;
    }
    input
        .tool_args
        .as_ref()
        .and_then(|args| args.get("action"))
        .and_then(|action| action.as_str())
        == Some("add")
}

/// Antigravity hands a hook the owner's last message itself, so its session log is not read.
/// A subagent's conversation has no such message: another agent's reach it as system messages.
fn owners_pick(input: &HookInput, tiers: &[Tier]) -> Result<Pick> {
    let mut session = Session::default();
    let last_message = input.owners_last_message.as_deref().unwrap_or_default();
    if !last_message.trim().is_empty() {
        session.owner_wrote(last_message, tiers);
    }
    Ok(session.pick())
}
