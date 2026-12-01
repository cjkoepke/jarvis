use super::session::Pick;
use super::tiers::Tier;
use super::{claude_transcript, Asking};
use crate::agents::claude::Claude;
use crate::agents::hooks::{HookInput, Provider, Reply, Trigger};
use crate::standards::Standards;
use anyhow::Result;

/// `Task` is the name older Claude Code versions gave the `Agent` tool.
pub const PROVIDER: Provider = Provider {
    agent: &Claude,
    triggers: &[Trigger {
        event: "PreToolUse",
        matcher: Some("Agent|Task|Workflow"),
    }],
    reply: hold,
};

const ASK_FOR_A_TIER: &str = "No tier is picked for starting agents. Load the `orchestration` skill, then ask the owner with \
AskUserQuestion which tier to use, one option per tier, each label starting with the tier's name:";
/// AskUserQuestion offers two to four options (https://code.claude.com/docs/en/agent-sdk/user-input#question-format).
const QUESTION_OPTIONS: std::ops::RangeInclusive<usize> = 2..=4;

fn hold(standards: &Standards) -> Result<Reply> {
    super::hold(
        standards,
        &Asking {
            instruction,
            owners_pick,
            gates_call: super::always,
        },
    )
}

fn owners_pick(input: &HookInput, tiers: &[Tier]) -> Result<Pick> {
    claude_transcript::owners_pick(super::session_log(input)?, tiers)
}

fn instruction(tiers: &[Tier]) -> &'static str {
    if QUESTION_OPTIONS.contains(&tiers.len()) {
        ASK_FOR_A_TIER
    } else {
        super::ASK_FOR_A_TYPED_TIER
    }
}
