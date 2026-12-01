mod antigravity;
mod claude;
mod claude_transcript;
mod codex;
mod codex_rollout;
mod session;
mod tiers;

use super::{Hook, HookInput, Reply};
use crate::check::{Check, CheckSubject};
use crate::standards::Standards;
use anyhow::{Context, Result};
use session::Pick;
use std::path::Path;
use tiers::{Tier, ORCHESTRATION_SKILL};

/// Holds back the tools that start agents until the owner has picked an orchestration tier.
pub static HOOK: Hook = Hook {
    name: "launch gate",
    status_message: "jarvis: orchestration tier",
    providers: &[claude::PROVIDER, codex::PROVIDER, antigravity::PROVIDER],
};

const TIERS: CheckSubject = CheckSubject {
    area: "Standards",
    name: "tiers",
};
const ASK_FOR_A_TYPED_TIER: &str =
    "No tier is picked for starting agents. Load the `orchestration` skill, show the owner these tiers and ask them to reply with the name of one:";
const HOW_LONG_IT_HOLDS: &str = "Their pick lets agents start until their next message.";

/// How one agent has its owner asked, and where it keeps what they said.
struct Asking {
    instruction: fn(&[Tier]) -> &'static str,
    owners_pick: fn(&HookInput, &[Tier]) -> Result<Pick>,
    gates_call: fn(&HookInput) -> bool,
}

fn always(_input: &HookInput) -> bool {
    true
}

/// Holds back a call from the main conversation until the owner has picked a tier since their
/// last message. A subagent's call goes through: starting that subagent already took a pick, and
/// it has no owner to ask. So does a call in a session nobody has written in.
fn hold(standards: &Standards, asking: &Asking) -> Result<Reply> {
    let tiers = tiers::offered(standards);
    if tiers.is_empty() {
        return Ok(Reply::Nothing);
    }
    let input = HookInput::from_stdin()?;
    if input.from_subagent || !(asking.gates_call)(&input) {
        return Ok(Reply::Nothing);
    }
    Ok(match (asking.owners_pick)(&input, &tiers)? {
        Pick::Made | Pick::NoOwner => Reply::Nothing,
        Pick::NotMade => Reply::Deny {
            reason: refusal((asking.instruction)(&tiers), &tiers),
        },
    })
}

fn session_log(input: &HookInput) -> Result<&Path> {
    input.transcript.as_deref().context("the agent named no session log")
}

fn ask_for_a_typed_tier(_tiers: &[Tier]) -> &'static str {
    ASK_FOR_A_TYPED_TIER
}

fn refusal(instruction: &str, tiers: &[Tier]) -> String {
    let options: Vec<String> = tiers.iter().map(|tier| format!("- {}", tier.line)).collect();
    format!("{instruction}\n{}\n{HOW_LONG_IT_HOLDS}", options.join("\n"))
}

/// The gate is silently off when the skill lists no tiers, so `status` says which it found.
pub fn check(standards: &Standards) -> Check {
    let names: Vec<String> = tiers::offered(standards).into_iter().map(|tier| tier.name).collect();
    let has_the_skill = standards.skills.iter().any(|skill| skill.name == ORCHESTRATION_SKILL);
    match (names.is_empty(), has_the_skill) {
        (false, _) => TIERS.ok(names.join(", ")),
        (true, true) => TIERS.fail(format!(
            "the `{ORCHESTRATION_SKILL}` skill lists no tiers, so agents start without a pick; \
             write each tier as `Name: what it means`, all as the sub-items of one list item"
        )),
        (true, false) => TIERS.warn(format!(
            "the standards have no `{ORCHESTRATION_SKILL}` skill, so agents start without a tier pick"
        )),
    }
}
