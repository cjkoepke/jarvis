mod antigravity;
mod claude;
mod codex;

use super::{Hook, Reply, Trigger};
use crate::standards::Standards;
use anyhow::Result;

/// Hands a session or a sub-agent the standards core as it starts.
pub static HOOK: Hook = Hook {
    name: "core delivery",
    status_message: "jarvis: working standards",
    providers: &[claude::PROVIDER, codex::PROVIDER, antigravity::PROVIDER],
};

/// Claude Code and Codex name these events alike.
const AS_A_SESSION_OR_A_SUBAGENT_STARTS: &[Trigger] = &[
    Trigger {
        event: "SessionStart",
        matcher: None,
    },
    Trigger {
        event: "SubagentStart",
        matcher: None,
    },
];

fn the_core(standards: &Standards) -> Result<Reply> {
    Ok(Reply::Context(standards.core.clone()))
}
