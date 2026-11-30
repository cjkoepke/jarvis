use super::session::{self, Pick, Session};
use super::tiers::Tier;
use anyhow::Result;
use serde_json::Value;
use std::path::Path;

const QUESTION_REPLY: &str = "<send_user_message_question_reply>";

/// Codex's session log, its rollout, is undocumented. These are the lines read from it, as
/// Codex 0.170 writes them: the `session_meta` line for where the session came from, and each
/// `item_completed` event holding a `UserMessage`, which is a message the owner typed or their
/// reply to a question Codex asked. A reply does not say which tiers the question offered, so it
/// neither makes a pick nor ends one.
pub fn owners_pick(rollout: &Path, tiers: &[Tier]) -> Result<Pick> {
    let mut session = Session::default();
    let mut started_without_an_owner = None;
    session::each_line(rollout, |line| {
        if !may_be_from_the_owner(line) {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let payload = &entry["payload"];
        if entry["type"] == "session_meta" {
            started_without_an_owner.get_or_insert(runs_without_an_owner(&payload["source"]));
        } else if payload["type"] == "item_completed" && payload["item"]["type"] == "UserMessage" {
            let message = text_of(&payload["item"]["content"]);
            if !message.trim_start().starts_with(QUESTION_REPLY) {
                session.owner_wrote(&message, tiers);
            }
        }
    })?;
    Ok(match started_without_an_owner {
        Some(true) => Pick::NoOwner,
        _ => session.pick(),
    })
}

fn may_be_from_the_owner(line: &str) -> bool {
    line.contains("\"UserMessage\"") || line.contains("\"session_meta\"")
}

/// `codex exec` is started by a script, and a subagent by another agent. The first
/// `session_meta` line is the session's own: a subagent's log carries its parent's after it.
fn runs_without_an_owner(source: &Value) -> bool {
    source == "exec" || source.get("subagent").is_some()
}

fn text_of(content: &Value) -> String {
    let texts: Vec<&str> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect();
    texts.join("\n")
}
