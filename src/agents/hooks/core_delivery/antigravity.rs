use crate::agents::antigravity::Antigravity;
use crate::agents::hooks::{Provider, Trigger};

/// Antigravity starts a subagent as a conversation of its own, so its `SessionStart` runs for
/// one as well and it has no event for subagents alone.
pub const PROVIDER: Provider = Provider {
    agent: &Antigravity,
    triggers: &[Trigger {
        event: "SessionStart",
        matcher: None,
    }],
    reply: super::the_core,
};
