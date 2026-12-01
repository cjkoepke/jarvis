mod antigravity;
mod antigravity_models;
mod antigravity_repo;
pub mod checks;
mod claude;
mod claude_models;
mod claude_repo;
mod claude_repo_trust;
mod codex;
mod codex_models;
mod codex_repo;
mod codex_trust;
pub mod hooks;
mod json_config;
pub mod skills;

use crate::check::requirement::Requirement;
use crate::git::repo::Repo;
use crate::paths::Env;
use anyhow::{Context, Result};
use hooks::Convention;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct ReviewModel {
    pub name: String,
    pub about: String,
}

pub struct ReviewRun<'a> {
    pub env: &'a Env,
    pub standards_dir: &'a Path,
    pub commit_file: Option<&'a Path>,
    pub repo: &'a Repo,
    pub model: Option<&'a str>,
}

pub enum Approval {
    NotRequired,
    Granted,
    Pending { next_step: &'static str },
}

pub trait Agent: Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn executable_name(&self) -> &'static str;
    fn hooks_file(&self, env: &Env) -> PathBuf;
    fn hook_convention(&self) -> Convention;
    fn skills_dir(&self, env: &Env) -> PathBuf;

    /// A headless run that cannot change files and reads the prompt on stdin. It must be
    /// able to read `standards_dir`.
    fn review_command(&self, run: &ReviewRun) -> Command;

    /// The same run without its read-only limits, so the person's and the repository's
    /// own agent settings decide whether it may edit files and commit them. An agent with no
    /// settings for one repository carries the rules itself, where the person trusted it.
    fn fixing_review_command(&self, run: &ReviewRun) -> Command;

    /// Whether a fixing run could change anything in `repo`. False only where the agent
    /// rules that out before the run starts.
    fn fixing_run_may_write(&self, _env: &Env, _repo: &Repo) -> bool {
        true
    }

    /// The reply in what a finished review run printed, for an agent that prints more than its
    /// reply. An agent that keeps a headless run among the person's own drops it here.
    fn conclude_review(&self, _env: &Env, reply_file: &Path) -> Result<String> {
        Ok(std::fs::read_to_string(reply_file)?)
    }

    /// What this agent's own settings must hold before a fixing reviewer may edit and
    /// commit in `repo`.
    fn fixing_requirements<'a>(&self, env: &'a Env, repo: &'a Repo) -> Vec<Requirement<'a>>;

    /// The models `jarvis settings` offers for the review. Any other name can be typed there.
    fn review_models(&self, env: &Env) -> Vec<ReviewModel>;

    fn approval(&self, _env: &Env) -> Approval {
        Approval::NotRequired
    }
}

pub fn all() -> Vec<&'static dyn Agent> {
    vec![&claude::Claude, &codex::Codex, &antigravity::Antigravity]
}

pub fn by_id(id: &str) -> Option<&'static dyn Agent> {
    all().into_iter().find(|agent| agent.id() == id)
}

pub fn chosen(ids: &[String]) -> Result<Vec<&'static dyn Agent>> {
    if ids.is_empty() {
        return Ok(all());
    }
    let known_ids: Vec<&str> = all().iter().map(|agent| agent.id()).collect();
    let mut selected: Vec<&'static dyn Agent> = Vec::with_capacity(ids.len());
    for id in ids {
        let agent = by_id(id).with_context(|| format!("unknown agent `{id}`; known agents: {}", known_ids.join(", ")))?;
        if !selected.iter().any(|existing| existing.id() == agent.id()) {
            selected.push(agent);
        }
    }
    Ok(selected)
}
