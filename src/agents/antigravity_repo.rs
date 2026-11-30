use super::checks::subject;
use super::{antigravity, json_config, Agent};
use crate::check::requirement::{Remedy, Requirement};
use crate::git::repo::Repo;
use crate::paths::Env;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::Path;

const TRUSTED_FOLDERS: &str = "trustedWorkspaces";

pub fn fixing_requirements<'a>(agent: &dyn Agent, env: &'a Env, repo: &'a Repo) -> Vec<Requirement<'a>> {
    let trust = subject(agent, "trust");
    let file = antigravity::settings_file(env);
    let folder = repo.root.display();
    vec![match trusted_folders(&file) {
        Ok(trusted) if holds(&trusted, &repo.root) => trust.ok(format!("{folder} is trusted in {}", file.display())).into(),
        Ok(_) => trust
            .fail(format!("{folder} is not trusted in {}; run `jarvis repo init`", file.display()))
            .remedied_by(Remedy {
                subject: agent.id(),
                summary: format!("trust for {folder} in {}", file.display()),
                grants_trust: true,
                change: Box::new(move || trust_folder(env, repo)),
            }),
        Err(error) => trust.fail(format!("{error:#}; repair that file")).into(),
    }]
}

pub fn is_trusted(env: &Env, repo: &Repo) -> bool {
    trusted_folders(&antigravity::settings_file(env)).is_ok_and(|trusted| holds(&trusted, &repo.root))
}

/// Reads the file again, so nothing Antigravity saved since the requirement was gathered is lost.
fn trust_folder(env: &Env, repo: &Repo) -> Result<()> {
    let file = antigravity::settings_file(env);
    let mut settings = json_config::read(&file)?;
    let trusted = settings.entry(TRUSTED_FOLDERS).or_insert_with(|| json!([]));
    let trusted = trusted
        .as_array_mut()
        .with_context(|| format!("`{TRUSTED_FOLDERS}` in {} is not a list", file.display()))?;
    if holds(trusted, &repo.root) {
        return Ok(());
    }
    trusted.push(Value::from(repo.root.to_string_lossy()));
    json_config::write(&file, &settings)
}

fn trusted_folders(settings_file: &Path) -> Result<Vec<Value>> {
    let settings = json_config::read(settings_file)?;
    match settings.get(TRUSTED_FOLDERS) {
        None => Ok(Vec::new()),
        Some(value) => value
            .as_array()
            .cloned()
            .with_context(|| format!("`{TRUSTED_FOLDERS}` in {} is not a list", settings_file.display())),
    }
}

/// Antigravity lists a folder the way the person reached it, which can be through a symlink.
fn holds(trusted: &[Value], folder: &Path) -> bool {
    trusted
        .iter()
        .filter_map(Value::as_str)
        .map(Path::new)
        .filter(|listed| listed.is_absolute())
        .filter_map(|listed| listed.canonicalize().ok())
        .any(|listed| listed == folder)
}
