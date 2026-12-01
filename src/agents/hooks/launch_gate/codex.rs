use super::session::Pick;
use super::tiers::Tier;
use super::{codex_rollout, Asking};
use crate::agents::codex::Codex;
use crate::agents::hooks::{HookInput, Provider, Reply, Trigger};
use crate::standards::Standards;
use anyhow::Result;

/// Codex names the tool `spawn_agent` to a hook, or that name with its namespace in front and
/// nothing between, as in `collaborationspawn_agent`. A matcher that is not only letters, digits,
/// `_` and `|` is a regular expression, so this one finds either
/// (`function_hook_tool_name` in https://github.com/openai/codex/blob/main/codex-rs/core/src/tools/registry.rs,
/// https://github.com/openai/codex/blob/main/codex-rs/hooks/src/engine/matcher.rs).
pub const PROVIDER: Provider = Provider {
    agent: &Codex,
    triggers: &[Trigger {
        event: "PreToolUse",
        matcher: Some("spawn_agent$"),
    }],
    reply: hold,
};

fn hold(standards: &Standards) -> Result<Reply> {
    super::hold(
        standards,
        &Asking {
            instruction: super::ask_for_a_typed_tier,
            owners_pick,
            gates_call: super::always,
        },
    )
}

fn owners_pick(input: &HookInput, tiers: &[Tier]) -> Result<Pick> {
    codex_rollout::owners_pick(super::session_log(input)?, tiers)
}
