use super::session::{self, Pick};
use super::tiers::Tier;
use anyhow::Result;
use serde_json::Value;
use std::ops::ControlFlow;
use std::path::Path;

const OWNER: &str = "human";

/// Claude Code's transcript format is undocumented. These are the entries read from it, as
/// Claude Code 2.1.332 writes them: a `user` entry whose `origin.kind` is `human`, an
/// `attachment` holding a `queued_command`, and a `user` entry whose `toolUseResult` holds the
/// questions and answers of an `AskUserQuestion`.
pub fn owners_pick(transcript: &Path, tiers: &[Tier]) -> Result<Pick> {
    let decided = session::find_line_from_end(transcript, |line| {
        if !may_be_from_the_owner(line) {
            return ControlFlow::Continue(());
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return ControlFlow::Continue(());
        };
        if entry["isSidechain"] == true || entry["isMeta"] == true {
            return ControlFlow::Continue(());
        }
        if let Some(message) = typed_message(&entry) {
            let picked = tiers.iter().any(|tier| tier.is_picked_by(&message));
            return ControlFlow::Break(if picked { Pick::Made } else { Pick::NotMade });
        }
        if entry["type"] == "user"
            && entry["origin"]["kind"].as_str().is_none_or(|kind| kind == OWNER)
            && entry["toolUseResult"].is_object()
            && answers_pick_tier(&entry["toolUseResult"], tiers)
        {
            return ControlFlow::Break(Pick::Made);
        }
        ControlFlow::Continue(())
    })?;
    Ok(decided.unwrap_or(Pick::NoOwner))
}

/// Transcripts reach hundreds of megabytes, so only lines that can hold a message or an answer are parsed.
fn may_be_from_the_owner(line: &str) -> bool {
    line.contains("\"human\"") || line.contains("\"answers\"")
}

/// A message that starts a turn is a `user` entry. One sent while Claude Code is working is kept
/// as an attachment instead. Background notifications carry another origin.
fn typed_message(entry: &Value) -> Option<String> {
    match entry["type"].as_str()? {
        "user" if entry["origin"]["kind"] == OWNER => text_of(&entry["message"]["content"]),
        "attachment" => {
            let queued = &entry["attachment"];
            let is_typed = queued["type"] == "queued_command" && queued["commandMode"] == "prompt" && queued["origin"]["kind"] == OWNER;
            is_typed.then(|| text_of(&queued["prompt"])).flatten()
        }
        _ => None,
    }
}

fn text_of(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(blocks) if blocks.iter().all(|block| block["type"] != "tool_result") => {
            let texts: Vec<&str> = blocks.iter().filter_map(|block| block["text"].as_str()).collect();
            Some(texts.join("\n"))
        }
        _ => None,
    }
}

fn answers_pick_tier(result: &Value, tiers: &[Tier]) -> bool {
    let Some(questions) = result["questions"].as_array() else {
        return false;
    };
    questions.iter().any(|question| {
        let Some(answer) = question["question"].as_str().and_then(|key| result["answers"][key].as_str()) else {
            return false;
        };
        let Some(options) = question["options"].as_array() else {
            return false;
        };
        if question["multiSelect"] == true {
            return false;
        }
        let tier_for_label = |label: &str| {
            tiers
                .iter()
                .filter(|tier| tier.starts_label(label))
                .max_by_key(|tier| tier.name.len())
        };
        let mut labels = options.iter().filter_map(|option| option["label"].as_str());
        let offered: Vec<_> = labels.clone().filter_map(tier_for_label).map(|tier| tier.name.as_str()).collect();
        if !tiers.iter().all(|tier| offered.contains(&tier.name.as_str())) {
            return false;
        }
        let typed_a_tier = tiers.iter().any(|tier| tier.is_picked_by(answer));
        typed_a_tier || (labels.any(|label| label == answer) && tier_for_label(answer).is_some())
    })
}
