use super::Convention;
use serde_json::{json, Value};

/// What a hook answers, whichever agent asked.
pub enum Reply {
    /// Text the agent puts in the model's context.
    Context(String),
}

impl Reply {
    /// The line the agent reads on the hook's stdout.
    pub fn on_the_wire(&self, convention: Convention, event: &str) -> String {
        let answer = match convention {
            Convention::ClaudeCode => self.as_claude_code_reads_it(event),
            Convention::Antigravity => self.as_antigravity_reads_it(),
        };
        answer.to_string()
    }

    /// The shape Claude Code and Codex share
    /// (https://code.claude.com/docs/en/hooks, https://learn.chatgpt.com/docs/hooks).
    fn as_claude_code_reads_it(&self, event: &str) -> Value {
        let Reply::Context(context) = self;
        json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": context } })
    }

    /// Antigravity takes context as a system message it adds to the conversation
    /// (https://antigravity.google/docs/hooks).
    fn as_antigravity_reads_it(&self) -> Value {
        let Reply::Context(context) = self;
        json!({ "injectSteps": [{ "systemMessage": { "systemMessage": context } }] })
    }
}
