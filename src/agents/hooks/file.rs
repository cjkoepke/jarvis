use super::{placements, Convention, Placement};
use crate::agents::json_config::{self, Config};
use crate::agents::Agent;
use crate::paths::Env;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::slice;

/// Claude Code keeps every hook in one table of its settings, event by event.
const CLAUDE_CODE_TABLE: &str = "hooks";
/// Antigravity's hooks file holds one such table per named hook, and this one is jarvis's.
const ANTIGRAVITY_TABLE: &str = "jarvis";
const HANDLERS: &str = "hooks";
const SWITCH: &str = "enabled";

enum TableCleanup {
    KeepSwitch,
    DropIfOnlySwitch,
}

pub fn register(agent: &dyn Agent, env: &Env) -> Result<()> {
    let path = agent.hooks_file(env);
    let mut config = json_config::read(&path)?;
    remove_jarvis_hooks(agent, &mut config, TableCleanup::KeepSwitch);

    let convention = agent.hook_convention();
    let table = table_jarvis_writes(convention);
    let events = config.entry(table).or_insert_with(|| json!({}));
    let events = events
        .as_object_mut()
        .with_context(|| format!("`{table}` in {} is not an object", path.display()))?;
    for placement in placements(agent) {
        let event = placement.trigger.event;
        let entries = events.entry(event).or_insert_with(|| json!([]));
        let entries = entries
            .as_array_mut()
            .with_context(|| format!("`{table}.{event}` in {} is not a list", path.display()))?;
        entries.push(entry(convention, &placement, env.shell_command(&subcommand(agent, event))));
    }
    json_config::write(&path, &config)
}

pub fn unregister(agent: &dyn Agent, env: &Env) -> Result<()> {
    let path = agent.hooks_file(env);
    if !path.exists() {
        return Ok(());
    }
    let mut config = json_config::read(&path)?;
    if !remove_jarvis_hooks(agent, &mut config, TableCleanup::DropIfOnlySwitch) {
        return Ok(());
    }
    if config.is_empty() {
        fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))
    } else {
        json_config::write(&path, &config)
    }
}

pub struct RegisteredHook {
    pub event: &'static str,
    pub group_index: usize,
    pub handler_index: usize,
    pub executable: PathBuf,
}

pub fn registered(agent: &dyn Agent, env: &Env) -> Vec<RegisteredHook> {
    let config = json_config::read(&agent.hooks_file(env)).unwrap_or_default();
    let tables: Vec<&Config> = tables_in(agent.hook_convention(), &config)
        .into_iter()
        .filter_map(|table| config.get(&table)?.as_object())
        .collect();
    let mut registered = Vec::new();
    for placement in placements(agent) {
        let event = placement.trigger.event;
        let subcommand = subcommand(agent, event);
        let entries = tables.iter().filter_map(|table| table.get(event)?.as_array());
        for (group_index, entry) in entries.flatten().enumerate() {
            if placement.trigger.matcher.is_some_and(|matcher| entry["matcher"] != matcher) {
                continue;
            }
            for (handler_index, handler) in handlers_of(entry).iter().enumerate() {
                let executable = command_of(handler).and_then(|command| env.executable_in(command, &subcommand));
                if let Some(executable) = executable {
                    registered.push(RegisteredHook {
                        event,
                        group_index,
                        handler_index,
                        executable,
                    });
                }
            }
        }
    }
    registered
}

/// Whether the person switched the jarvis hooks off in the hooks file itself, which Antigravity
/// lets them do with `"enabled": false` beside a named hook's events. jarvis leaves that key alone.
pub fn switched_off(agent: &dyn Agent, env: &Env) -> bool {
    let Convention::Antigravity = agent.hook_convention() else {
        return false;
    };
    let config = json_config::read(&agent.hooks_file(env)).unwrap_or_default();
    let mut named_hooks = config.values().filter_map(Value::as_object);
    named_hooks.any(|events| events.get(SWITCH) == Some(&Value::Bool(false)) && holds_a_jarvis_hook(agent, events))
}

fn holds_a_jarvis_hook(agent: &dyn Agent, events: &Config) -> bool {
    let mut entries = events.values().filter_map(Value::as_array).flatten();
    entries.any(|entry| handlers_of(entry).iter().any(|handler| is_jarvis_hook(agent, handler)))
}

/// What follows `jarvis --home <home>` on the line an agent runs: `Cmd::Hook` spelled out.
fn subcommand(agent: &dyn Agent, event: &str) -> String {
    format!("hook {} {event}", agent.id())
}

fn table_jarvis_writes(convention: Convention) -> &'static str {
    match convention {
        Convention::ClaudeCode => CLAUDE_CODE_TABLE,
        Convention::Antigravity => ANTIGRAVITY_TABLE,
    }
}

/// The keys of a hooks file that hold a table of events, each event with its list of entries.
/// In Antigravity's file that is every key, one per named hook.
fn tables_in(convention: Convention, config: &Config) -> Vec<String> {
    match convention {
        Convention::ClaudeCode => vec![CLAUDE_CODE_TABLE.to_string()],
        Convention::Antigravity => config.keys().cloned().collect(),
    }
}

/// One entry of an event's list. Claude Code always wraps a handler in a group. Antigravity
/// does so only for a tool event, which is the kind that has a matcher, and lists the handler
/// of any other event bare. It has no status message to show.
fn entry(convention: Convention, placement: &Placement, command: String) -> Value {
    let handler = match convention {
        Convention::ClaudeCode => json!({ "type": "command", "command": command, "statusMessage": placement.hook.status_message }),
        Convention::Antigravity => json!({ "type": "command", "command": command }),
    };
    match (placement.trigger.matcher, convention) {
        (Some(matcher), _) => json!({ "matcher": matcher, (HANDLERS): [handler] }),
        (None, Convention::ClaudeCode) => json!({ (HANDLERS): [handler] }),
        (None, Convention::Antigravity) => handler,
    }
}

/// The handlers of a group, or the entry itself where it is a bare handler.
fn handlers_of(entry: &Value) -> &[Value] {
    match entry.get(HANDLERS).and_then(Value::as_array) {
        Some(handlers) => handlers,
        None => slice::from_ref(entry),
    }
}

fn command_of(handler: &Value) -> Option<&str> {
    handler.get("command").and_then(Value::as_str)
}

fn is_jarvis_hook(agent: &dyn Agent, handler: &Value) -> bool {
    command_of(handler).is_some_and(|command| command.contains("jarvis") && command.contains(&format!(" hook {} ", agent.id())))
}

/// Returns whether anything was removed. What jarvis leaves empty goes with it: a group, an
/// event's list, and the table that held them.
fn remove_jarvis_hooks(agent: &dyn Agent, config: &mut Config, cleanup: TableCleanup) -> bool {
    let mut removed_any = false;
    for table in tables_in(agent.hook_convention(), config) {
        let Some(events) = config.get_mut(&table).and_then(Value::as_object_mut) else {
            continue;
        };
        if !remove_jarvis_hooks_from(agent, events) {
            continue;
        }
        removed_any = true;
        events.retain(|_, entries| !entries.as_array().is_some_and(|entries| entries.is_empty()));
        let only_switch_remains =
            matches!(cleanup, TableCleanup::DropIfOnlySwitch) && table == ANTIGRAVITY_TABLE && events.keys().all(|key| key == SWITCH);
        if events.is_empty() || only_switch_remains {
            config.shift_remove(&table);
        }
    }
    removed_any
}

fn remove_jarvis_hooks_from(agent: &dyn Agent, events: &mut Config) -> bool {
    let mut removed_any = false;
    for entries in events.values_mut().filter_map(Value::as_array_mut) {
        entries.retain_mut(|entry| {
            let Some(handlers) = entry.get_mut(HANDLERS).and_then(Value::as_array_mut) else {
                let is_a_bare_jarvis_handler = is_jarvis_hook(agent, entry);
                removed_any |= is_a_bare_jarvis_handler;
                return !is_a_bare_jarvis_handler;
            };
            let handlers_before = handlers.len();
            handlers.retain(|handler| !is_jarvis_hook(agent, handler));
            let removed_here = handlers.len() != handlers_before;
            removed_any |= removed_here;
            let group_is_now_empty = removed_here && handlers.is_empty();
            !group_is_now_empty
        });
    }
    removed_any
}
