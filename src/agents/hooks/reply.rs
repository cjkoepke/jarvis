use super::Convention;
use serde_json::{json, Value};

/// What a hook answers, whichever agent asked.
pub enum Reply {
    /// Text the agent puts in the model's context.
    Context(String),
    /// The tool call does not run, and the model is told why.
    Deny { reason: String },
    /// The agent carries on as if the hook were not there.
    Nothing,
}

impl Reply {
    /// The line the agent reads on the hook's stdout.
    pub fn on_the_wire(&self, convention: Convention, event: &str) -> Option<String> {
        let answer = match convention {
            Convention::ClaudeCode => self.as_claude_code_reads_it(event),
            Convention::Antigravity => self.as_antigravity_reads_it(),
        };
        answer.map(|answer| answer.to_string())
    }

    /// The shape Claude Code and Codex share
    /// (https://code.claude.com/docs/en/hooks, https://learn.chatgpt.com/docs/hooks).
    fn as_claude_code_reads_it(&self, event: &str) -> Option<Value> {
        let answer = match self {
            Reply::Context(context) => json!({ "hookEventName": event, "additionalContext": context }),
            Reply::Deny { reason } => json!({ "hookEventName": event, "permissionDecision": "deny", "permissionDecisionReason": reason }),
            Reply::Nothing => return None,
        };
        Some(json!({ "hookSpecificOutput": answer }))
    }

    /// Antigravity takes context as a system message it adds to the conversation, and carries
    /// on with a tool call when a hook prints nothing (https://antigravity.google/docs/hooks).
    fn as_antigravity_reads_it(&self) -> Option<Value> {
        match self {
            Reply::Context(context) => Some(json!({ "injectSteps": [{ "systemMessage": { "systemMessage": context } }] })),
            Reply::Deny { reason } => Some(json!({ "decision": "deny", "reason": reason })),
            Reply::Nothing => None,
        }
    }
}
