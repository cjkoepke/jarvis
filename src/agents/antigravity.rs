use super::hooks::Convention;
use super::{antigravity_models, antigravity_repo, hooks, Agent, Approval, ReviewModel, ReviewRun};
use crate::check::requirement::Requirement;
use crate::git::repo::Repo;
use crate::paths::Env;
use crate::process;
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub(super) const EXECUTABLE: &str = "agy";

const CLEANUP_TIME_LIMIT: Duration = Duration::from_secs(10);

const ASK_BEFORE_AN_EDIT: &str = "";
const ACCEPT_EDITS: &str = "accept-edits";
const RUN_SANDBOXED_COMMANDS_UNASKED: &str = "proceed-in-sandbox";
const WRITING_ANY_FILE: &str = "write_file(*)";
/// The sandbox keeps `.git` read-only, so these are the commands that may leave it.
const COMMITTING: [&str; 3] = ["command(git add)", "command(git commit)", "command(git restore)"];

const HOW_TO_SWITCH_ON: &str = "open Antigravity, run /hooks and switch the jarvis hooks back on; Antigravity skips them until then";

pub struct Antigravity;

pub(super) fn settings_file(env: &Env) -> PathBuf {
    env.home.join(".gemini/antigravity-cli/settings.json")
}

/// What `--output-format json` prints when a run ends.
#[derive(Deserialize)]
struct FinishedRun {
    conversation_id: String,
    #[serde(default)]
    response: String,
}

impl Antigravity {
    /// Antigravity's permission rules, `toolPermission` and its default mode have no flag, only
    /// settings, which `--settings` sets for one run. Without `--print` it reads the prompt on stdin.
    fn headless_command(&self, run: &ReviewRun, settings: &Value) -> Command {
        let mut command = Command::new(EXECUTABLE);
        command.env("HOME", &run.env.home);
        command.args(["--output-format", "json", "--settings"]).arg(settings.to_string());
        if let Some(model) = run.model {
            command.args(["--model", model]);
        }
        command
    }
}

fn reading(folder: &Path) -> String {
    format!("read_file({})", folder.display())
}

fn review_inputs(run: &ReviewRun) -> Vec<String> {
    std::iter::once(run.standards_dir).chain(run.commit_file).map(reading).collect()
}

/// Antigravity keeps every run, a headless one too, and has no flag against it. It finds a
/// conversation by the start of its id, so a run that got none is left alone.
fn forget(env: &Env, conversation_id: &str) {
    if conversation_id.trim().is_empty() {
        return;
    }
    let mut cleanup = Command::new(EXECUTABLE);
    cleanup
        .args(["conversations", "clean", "--yes", "--", conversation_id])
        .env("HOME", &env.home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut cleaning) = process::spawn(&mut cleanup) {
        process::wait_within(&mut cleaning, CLEANUP_TIME_LIMIT).ok();
    }
}

impl Agent for Antigravity {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn display_name(&self) -> &'static str {
        "Antigravity"
    }

    fn executable_name(&self) -> &'static str {
        EXECUTABLE
    }

    fn hooks_file(&self, env: &Env) -> PathBuf {
        env.home.join(".gemini/config/hooks.json")
    }

    fn hook_convention(&self) -> Convention {
        Convention::Antigravity
    }

    fn skills_dir(&self, env: &Env) -> PathBuf {
        env.home.join(".gemini/config/skills")
    }

    fn review_models(&self, env: &Env) -> Vec<ReviewModel> {
        antigravity_models::offered(env)
    }

    fn approval(&self, env: &Env) -> Approval {
        match hooks::file::switched_off(self, env) {
            true => Approval::Pending {
                next_step: HOW_TO_SWITCH_ON,
            },
            false => Approval::NotRequired,
        }
    }

    fn review_command(&self, run: &ReviewRun) -> Command {
        let cannot_write = json!({
            "agentMode": ASK_BEFORE_AN_EDIT,
            "enableTerminalSandbox": true,
            "toolPermission": RUN_SANDBOXED_COMMANDS_UNASKED,
            "permissions": { "allow": review_inputs(run), "deny": [WRITING_ANY_FILE] },
        });
        self.headless_command(run, &cannot_write)
    }

    fn fixing_review_command(&self, run: &ReviewRun) -> Command {
        if !self.fixing_run_may_write(run.env, run.repo) {
            return self.review_command(run);
        }
        let mut allowed = review_inputs(run);
        allowed.extend(COMMITTING.map(String::from));
        let may_edit_and_commit = json!({
            "agentMode": ACCEPT_EDITS,
            "enableTerminalSandbox": true,
            "toolPermission": RUN_SANDBOXED_COMMANDS_UNASKED,
            "permissions": { "allow": allowed },
        });
        self.headless_command(run, &may_edit_and_commit)
    }

    fn fixing_run_may_write(&self, env: &Env, repo: &Repo) -> bool {
        antigravity_repo::is_trusted(env, repo)
    }

    fn fixing_requirements<'a>(&self, env: &'a Env, repo: &'a Repo) -> Vec<Requirement<'a>> {
        antigravity_repo::fixing_requirements(self, env, repo)
    }

    fn conclude_review(&self, env: &Env, reply_file: &Path) -> Result<String> {
        let printed = fs::read_to_string(reply_file)?;
        let run: FinishedRun = serde_json::from_str(&printed).context("reading Antigravity's review response")?;
        forget(env, &run.conversation_id);
        fs::write(reply_file, &run.response)?;
        Ok(run.response)
    }
}
