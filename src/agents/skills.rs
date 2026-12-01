use super::Agent;
use crate::files::{copy_dir, replace_dir, same_contents, sorted_entries};
use crate::paths::Env;
use crate::standards::{Skill, Standards};
use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

const INSTALLED_BY_JARVIS: &str = ".jarvis";

/// Returns one message per skill that was skipped.
pub fn install(agent: &dyn Agent, env: &Env, standards: &Standards) -> Result<Vec<String>> {
    let skills_dir = agent.skills_dir(env);
    fs::create_dir_all(&skills_dir).with_context(|| format!("creating {}", skills_dir.display()))?;
    let mut skipped = Vec::new();
    for skill in &standards.skills {
        let destination = skills_dir.join(&skill.name);
        if destination.symlink_metadata().is_ok() && !is_installed_by_jarvis(&destination) {
            skipped.push(format!(
                "skipped skill `{}`: {} exists and was not installed by jarvis",
                skill.name,
                destination.display()
            ));
            continue;
        }
        let staged = tempfile::Builder::new()
            .prefix(".jarvis-skill-")
            .tempdir_in(&skills_dir)
            .with_context(|| format!("staging skill `{}`", skill.name))?;
        fs::write(
            staged.path().join(INSTALLED_BY_JARVIS),
            "Installed by jarvis. Changes here are overwritten by `jarvis install`.\n",
        )?;
        copy_dir(&skill.dir, staged.path())?;
        replace_dir(staged.path(), &destination)?;
        let _ = staged.keep();
    }
    for dropped in no_longer_in_standards(agent, env, standards) {
        fs::remove_dir_all(skills_dir.join(dropped))?;
    }
    Ok(skipped)
}

pub fn remove(agent: &dyn Agent, env: &Env) -> Result<()> {
    let skills_dir = agent.skills_dir(env);
    if !skills_dir.is_dir() {
        return Ok(());
    }
    for skill_dir in sorted_entries(&skills_dir)?.into_iter().filter(|dir| is_installed_by_jarvis(dir)) {
        fs::remove_dir_all(&skill_dir)?;
    }
    Ok(())
}

pub fn not_installed<'a>(agent: &dyn Agent, env: &Env, standards: &'a Standards) -> Vec<&'a str> {
    let skills_dir = agent.skills_dir(env);
    let skill_names = standards.skills.iter().map(|skill| skill.name.as_str());
    skill_names.filter(|name| !is_installed_by_jarvis(&skills_dir.join(name))).collect()
}

pub fn out_of_date<'a>(agent: &dyn Agent, env: &Env, standards: &'a Standards) -> Vec<&'a str> {
    let skills_dir = agent.skills_dir(env);
    let differs_from_standards = |skill: &&Skill| {
        let installed = skills_dir.join(&skill.name);
        is_installed_by_jarvis(&installed) && !same_contents(&skill.dir, &installed, Some(INSTALLED_BY_JARVIS))
    };
    standards
        .skills
        .iter()
        .filter(differs_from_standards)
        .map(|skill| skill.name.as_str())
        .collect()
}

/// The skills an earlier install copied that the standards have since lost.
pub fn no_longer_in_standards(agent: &dyn Agent, env: &Env, standards: &Standards) -> Vec<String> {
    let installed = sorted_entries(&agent.skills_dir(env)).unwrap_or_default().into_iter();
    let names = installed
        .filter(|dir| is_installed_by_jarvis(dir))
        .filter_map(|dir| Some(dir.file_name()?.to_str()?.to_string()));
    let is_in_standards = |name: &String| standards.skills.iter().any(|skill| skill.name == *name);
    names.filter(|name| !is_in_standards(name)).collect()
}

fn is_installed_by_jarvis(skill_dir: &Path) -> bool {
    skill_dir.join(INSTALLED_BY_JARVIS).exists()
}
