use crate::agents::antigravity::Antigravity;
use crate::agents::hooks::Provider;

/// Antigravity starts a subagent as a conversation of its own, so its `SessionStart` runs for
/// one as well and it has no event for subagents alone.
pub const PROVIDER: Provider = Provider {
    agent: &Antigravity,
    events: &["SessionStart"],
    reply: super::the_core,
};
