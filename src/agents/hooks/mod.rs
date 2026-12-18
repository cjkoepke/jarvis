mod core_delivery;
pub mod file;
mod reply;

pub use reply::Reply;

use super::Agent;
use crate::standards::Standards;
use anyhow::Result;

/// How an agent keeps hooks in its file, and the JSON it reads back from a hook.
#[derive(Clone, Copy)]
pub enum Convention {
    /// Claude Code's, which Codex follows.
    ClaudeCode,
    Antigravity,
}

/// Something jarvis has agents run at set moments of a session.
pub struct Hook {
    pub name: &'static str,
    /// What the agent shows while the hook runs.
    pub status_message: &'static str,
    pub providers: &'static [Provider],
}

/// One hook as one agent runs it, on those of the agent's events.
pub struct Provider {
    pub agent: &'static dyn Agent,
    pub events: &'static [&'static str],
    pub reply: fn(&Standards) -> Result<Reply>,
}

/// One handler jarvis keeps in an agent's hooks file.
pub struct Placement {
    pub hook: &'static Hook,
    pub provider: &'static Provider,
    pub event: &'static str,
}

pub fn all() -> Vec<&'static Hook> {
    vec![&core_delivery::HOOK]
}

pub fn placements(agent: &dyn Agent) -> Vec<Placement> {
    let mut placements = Vec::new();
    for hook in all() {
        for provider in hook.providers.iter().filter(|provider| provider.agent.id() == agent.id()) {
            for event in provider.events {
                placements.push(Placement { hook, provider, event });
            }
        }
    }
    placements
}

/// The handler a registered `jarvis hook <agent> <event>` runs.
pub fn placed_on(agent: &dyn Agent, event: &str) -> Option<Placement> {
    placements(agent).into_iter().find(|placement| placement.event == event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents;

    #[test]
    fn an_agent_event_runs_one_hook_so_the_registered_command_names_it() {
        for agent in agents::all() {
            let mut events: Vec<&str> = placements(agent).iter().map(|placement| placement.event).collect();
            let placed = events.len();
            events.sort_unstable();
            events.dedup();
            assert_eq!(events.len(), placed, "{} has two hooks on one event", agent.id());
        }
    }
}
